use crate::config::{Config, KNOWN_RULES};
use crate::llm::{generate_context_pack, mock::MockLlmClient};
use crate::model::{AnalysisInput, ChangedFile, PrMetadata};
use crate::rules;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub name: String,
    #[serde(default)]
    pub pr: PrMetadata,
    pub files: Vec<ChangedFile>,
    #[serde(default)]
    pub patches: BTreeMap<String, String>,
    /// Rule ids a human annotator says should fire; the ground truth for
    /// per-rule metrics.
    #[serde(default)]
    pub expected_rule_ids: Vec<String>,
    /// Rule ids a human reviewer confirmed as true positives.
    #[serde(default)]
    pub confirmed_rule_ids: Vec<String>,
    /// Manual 1-5 usefulness score for the context pack.
    #[serde(default)]
    pub utility_score: Option<f32>,
    /// Canned LLM reply used with `eval --mock-llm`.
    #[serde(default)]
    pub mock_context_pack: Option<serde_json::Value>,
    /// Free-text annotation context (why these expectations, what to watch).
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureResult {
    pub name: String,
    pub expected: Vec<String>,
    pub actual: Vec<String>,
    pub precision: f32,
    pub recall: f32,
    pub invalid_citations: Option<usize>,
    pub utility_score: Option<f32>,
    pub elapsed_ms: u128,
}

/// Per-rule confusion counts across a fixture set. `precision`/`recall` are
/// `None` when their denominator is zero (rendered as `n/a`), so a rule that
/// never fired or was never expected does not masquerade as perfect or broken.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuleMetrics {
    pub rule_id: String,
    pub true_positives: usize,
    pub false_positives: usize,
    pub false_negatives: usize,
    pub precision: Option<f32>,
    pub recall: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvalSummary {
    pub fixtures: usize,
    pub mean_precision: f32,
    pub mean_recall: f32,
    pub mean_utility: Option<f32>,
    pub total_invalid_citations: usize,
    pub results: Vec<FixtureResult>,
    pub rule_metrics: Vec<RuleMetrics>,
}

/// Validation outcome for one fixture file.
#[derive(Debug, Clone)]
pub struct FixtureFileCheck {
    pub path: PathBuf,
    pub name: Option<String>,
    pub errors: Vec<String>,
}

/// Validation outcome for a whole fixture set; every file is reported, even
/// when others fail to parse.
#[derive(Debug, Clone)]
pub struct FixtureCheckReport {
    pub files: Vec<FixtureFileCheck>,
}

impl FixtureCheckReport {
    pub fn is_valid(&self) -> bool {
        self.files.iter().all(|file| file.errors.is_empty())
    }

    pub fn error_count(&self) -> usize {
        self.files.iter().map(|file| file.errors.len()).sum()
    }
}

fn fixture_paths(path: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = Vec::new();
    if path.is_dir() {
        for entry in
            std::fs::read_dir(path).with_context(|| format!("reading {}", path.display()))?
        {
            let entry = entry?;
            let candidate = entry.path();
            if candidate
                .extension()
                .map(|ext| ext == "json")
                .unwrap_or(false)
            {
                files.push(candidate);
            }
        }
        files.sort();
    } else {
        files.push(path.to_path_buf());
    }
    Ok(files)
}

pub fn load_fixture_files(path: &Path) -> Result<Vec<(PathBuf, Fixture)>> {
    fixture_paths(path)?
        .iter()
        .map(|file| {
            let text = std::fs::read_to_string(file)
                .with_context(|| format!("reading {}", file.display()))?;
            let fixture = serde_json::from_str(&text)
                .with_context(|| format!("parsing fixture {}", file.display()))?;
            Ok((file.clone(), fixture))
        })
        .collect()
}

pub fn load_fixtures(path: &Path) -> Result<Vec<Fixture>> {
    Ok(load_fixture_files(path)?
        .into_iter()
        .map(|(_, fixture)| fixture)
        .collect())
}

fn check_rule_ids(field: &str, ids: &[String], errors: &mut Vec<String>) {
    let mut seen: HashSet<&str> = HashSet::new();
    for id in ids {
        if !KNOWN_RULES.contains(&id.as_str()) {
            errors.push(format!(
                "{field} contains unknown rule id {id:?} (known: {})",
                KNOWN_RULES.join(", ")
            ));
        }
        if !seen.insert(id.as_str()) {
            errors.push(format!("{field} contains duplicate rule id {id:?}"));
        }
    }
}

/// Semantic checks for one fixture. Error messages name fields and ids only;
/// patch content is never echoed (it may contain secrets in a real dataset).
fn validate_fixture(fixture: &Fixture) -> Vec<String> {
    let mut errors = Vec::new();
    if fixture.name.trim().is_empty() {
        errors.push("name must not be empty".into());
    }
    if fixture.files.is_empty() {
        errors.push("files must contain at least one changed file".into());
    }
    let mut seen_paths: HashSet<&str> = HashSet::new();
    for file in &fixture.files {
        if file.path.trim().is_empty() {
            errors.push("files contains an entry with an empty path".into());
        } else if !seen_paths.insert(file.path.as_str()) {
            errors.push(format!("files contains duplicate path {:?}", file.path));
        }
    }
    check_rule_ids("expected_rule_ids", &fixture.expected_rule_ids, &mut errors);
    check_rule_ids(
        "confirmed_rule_ids",
        &fixture.confirmed_rule_ids,
        &mut errors,
    );
    for id in &fixture.confirmed_rule_ids {
        if !fixture.expected_rule_ids.contains(id) {
            errors.push(format!(
                "confirmed_rule_ids contains {id:?} which is not in expected_rule_ids"
            ));
        }
    }
    if let Some(score) = fixture.utility_score {
        if !(1.0..=5.0).contains(&score) {
            errors.push(format!(
                "utility_score must be between 1 and 5, got {score}"
            ));
        }
    }
    for patch_path in fixture.patches.keys() {
        if !seen_paths.contains(patch_path.as_str()) {
            errors.push(format!(
                "patches contains {patch_path:?} which is not one of the changed files"
            ));
        }
    }
    errors
}

/// Validate a fixture file or directory, reporting every problem per file
/// instead of failing on the first one.
pub fn check_fixtures(path: &Path) -> Result<FixtureCheckReport> {
    let mut files: Vec<FixtureFileCheck> = Vec::new();
    let mut first_seen: HashMap<String, PathBuf> = HashMap::new();
    for file in fixture_paths(path)? {
        let parsed = std::fs::read_to_string(&file)
            .map_err(|err| format!("reading fixture: {err}"))
            .and_then(|text| {
                serde_json::from_str::<Fixture>(&text)
                    .map_err(|err| format!("parsing fixture: {err}"))
            });
        match parsed {
            Ok(fixture) => {
                let mut errors = validate_fixture(&fixture);
                if let Some(first) = first_seen.get(&fixture.name) {
                    errors.push(format!(
                        "duplicate fixture name {:?} (first defined in {})",
                        fixture.name,
                        first.display()
                    ));
                } else {
                    first_seen.insert(fixture.name.clone(), file.clone());
                }
                files.push(FixtureFileCheck {
                    path: file,
                    name: Some(fixture.name),
                    errors,
                });
            }
            Err(message) => files.push(FixtureFileCheck {
                path: file,
                name: None,
                errors: vec![message],
            }),
        }
    }
    if files.is_empty() {
        bail!("no fixture JSON files found at {}", path.display());
    }
    Ok(FixtureCheckReport { files })
}

pub fn render_check_report(report: &FixtureCheckReport) -> String {
    let mut out = String::new();
    for file in &report.files {
        if file.errors.is_empty() {
            out.push_str(&format!(
                "ok    {} ({})\n",
                file.path.display(),
                file.name.as_deref().unwrap_or("?")
            ));
        } else {
            for error in &file.errors {
                out.push_str(&format!("error {}: {error}\n", file.path.display()));
            }
        }
    }
    if report.is_valid() {
        out.push_str(&format!("{} fixture(s) valid\n", report.files.len()));
    } else {
        out.push_str(&format!(
            "{} error(s) in {} fixture file(s)\n",
            report.error_count(),
            report.files.len()
        ));
    }
    out
}

fn ratio(numerator: usize, denominator: usize) -> f32 {
    if denominator == 0 {
        1.0
    } else {
        numerator as f32 / denominator as f32
    }
}

fn ratio_opt(numerator: usize, denominator: usize) -> Option<f32> {
    if denominator == 0 {
        None
    } else {
        Some(numerator as f32 / denominator as f32)
    }
}

/// Aggregate per-rule TP/FP/FN over fixture results, using expected rule ids
/// as ground truth. Every known rule gets a row (coverage gaps stay visible);
/// unknown ids that appear anyway are appended in sorted order.
pub fn rule_metrics(results: &[FixtureResult]) -> Vec<RuleMetrics> {
    let mut ids: Vec<String> = KNOWN_RULES.iter().map(|id| id.to_string()).collect();
    let mut unknown: Vec<String> = Vec::new();
    for result in results {
        for id in result.expected.iter().chain(result.actual.iter()) {
            if !ids.contains(id) && !unknown.contains(id) {
                unknown.push(id.clone());
            }
        }
    }
    unknown.sort();
    ids.extend(unknown);

    ids.into_iter()
        .map(|rule_id| {
            let (mut tp, mut fp, mut fn_) = (0usize, 0usize, 0usize);
            for result in results {
                let expected = result.expected.contains(&rule_id);
                let actual = result.actual.contains(&rule_id);
                match (expected, actual) {
                    (true, true) => tp += 1,
                    (false, true) => fp += 1,
                    (true, false) => fn_ += 1,
                    (false, false) => {}
                }
            }
            RuleMetrics {
                precision: ratio_opt(tp, tp + fp),
                recall: ratio_opt(tp, tp + fn_),
                rule_id,
                true_positives: tp,
                false_positives: fp,
                false_negatives: fn_,
            }
        })
        .collect()
}

pub fn run_fixture(fixture: &Fixture, config: &Config, mock_llm: bool) -> FixtureResult {
    let started = Instant::now();
    let mut files = fixture.files.clone();
    for file in &mut files {
        file.area = config.classify(&file.path);
    }
    let input = AnalysisInput {
        pr: fixture.pr.clone(),
        files,
        patches: fixture.patches.clone(),
    };
    let findings = rules::run(&input, config);
    let actual: Vec<String> = findings.iter().map(|f| f.rule_id.clone()).collect();
    let expected_set: HashSet<&str> = fixture
        .expected_rule_ids
        .iter()
        .map(String::as_str)
        .collect();
    let actual_set: HashSet<&str> = actual.iter().map(String::as_str).collect();
    let confirmed: HashSet<&str> = fixture
        .confirmed_rule_ids
        .iter()
        .map(String::as_str)
        .collect();
    // Precision against human confirmation when available, else expectations.
    let precision_base = if confirmed.is_empty() {
        &expected_set
    } else {
        &confirmed
    };
    let true_positives = actual_set.intersection(precision_base).count();
    let recalled = actual_set.intersection(&expected_set).count();

    let invalid_citations = if mock_llm {
        fixture.mock_context_pack.as_ref().map(|value| {
            let mock = MockLlmClient::single(value.to_string());
            match generate_context_pack(&mock, &input, &findings, config) {
                Ok((_, validation)) => validation.invalid_citations,
                Err(_) => usize::MAX,
            }
        })
    } else {
        None
    };

    let precision = ratio(true_positives, actual_set.len());
    let recall = ratio(recalled, expected_set.len());
    FixtureResult {
        name: fixture.name.clone(),
        expected: fixture.expected_rule_ids.clone(),
        actual,
        precision,
        recall,
        invalid_citations,
        utility_score: fixture.utility_score,
        elapsed_ms: started.elapsed().as_millis(),
    }
}

pub fn run(path: &Path, config: &Config, mock_llm: bool) -> Result<EvalSummary> {
    // Refuse to publish metrics over a corrupt set; `eval --check` lists
    // every problem in one pass.
    let report = check_fixtures(path)?;
    if !report.is_valid() {
        bail!(
            "invalid fixture set ({} error(s)); run with --check for details:\n{}",
            report.error_count(),
            render_check_report(&report)
        );
    }
    let fixtures = load_fixtures(path)?;
    let results: Vec<FixtureResult> = fixtures
        .iter()
        .map(|fixture| run_fixture(fixture, config, mock_llm))
        .collect();
    let count = results.len().max(1) as f32;
    let utilities: Vec<f32> = results.iter().filter_map(|r| r.utility_score).collect();
    Ok(EvalSummary {
        fixtures: results.len(),
        mean_precision: results.iter().map(|r| r.precision).sum::<f32>() / count,
        mean_recall: results.iter().map(|r| r.recall).sum::<f32>() / count,
        mean_utility: if utilities.is_empty() {
            None
        } else {
            Some(utilities.iter().sum::<f32>() / utilities.len() as f32)
        },
        total_invalid_citations: results
            .iter()
            .filter_map(|r| r.invalid_citations)
            .filter(|value| *value != usize::MAX)
            .sum(),
        rule_metrics: rule_metrics(&results),
        results,
    })
}

fn format_ratio(value: Option<f32>) -> String {
    value
        .map(|value| format!("{value:.2}"))
        .unwrap_or_else(|| "n/a".into())
}

pub fn to_markdown(summary: &EvalSummary) -> String {
    let mut out = String::new();
    out.push_str(
        "| Fixture | Expected | Actual | Precision | Recall | Invalid citations | Utility | ms |\n",
    );
    out.push_str("|---|---|---|---:|---:|---:|---:|---:|\n");
    for result in &summary.results {
        out.push_str(&format!(
            "| {} | {} | {} | {:.2} | {:.2} | {} | {} | {} |\n",
            result.name,
            result.expected.join(", "),
            result.actual.join(", "),
            result.precision,
            result.recall,
            result
                .invalid_citations
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".into()),
            result
                .utility_score
                .map(|value| format!("{value:.1}"))
                .unwrap_or_else(|| "-".into()),
            result.elapsed_ms
        ));
    }
    out.push_str(&format!(
        "\nFixtures: {} · mean precision {:.2} · mean recall {:.2}",
        summary.fixtures, summary.mean_precision, summary.mean_recall
    ));
    if let Some(utility) = summary.mean_utility {
        out.push_str(&format!(" · mean utility {utility:.2}/5"));
    }
    out.push_str(&format!(
        " · invalid citations {}\n",
        summary.total_invalid_citations
    ));

    out.push_str("\nPer-rule metrics (ground truth: expected_rule_ids):\n\n");
    out.push_str("| Rule | TP | FP | FN | Precision | Recall |\n");
    out.push_str("|---|---:|---:|---:|---:|---:|\n");
    for metrics in &summary.rule_metrics {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            metrics.rule_id,
            metrics.true_positives,
            metrics.false_positives,
            metrics.false_negatives,
            format_ratio(metrics.precision),
            format_ratio(metrics.recall)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(name: &str, expected: &[&str], actual: &[&str]) -> FixtureResult {
        FixtureResult {
            name: name.into(),
            expected: expected.iter().map(|id| id.to_string()).collect(),
            actual: actual.iter().map(|id| id.to_string()).collect(),
            precision: 0.0,
            recall: 0.0,
            invalid_citations: None,
            utility_score: None,
            elapsed_ms: 0,
        }
    }

    fn metrics_for<'a>(metrics: &'a [RuleMetrics], rule_id: &str) -> &'a RuleMetrics {
        metrics
            .iter()
            .find(|m| m.rule_id == rule_id)
            .expect("rule row present")
    }

    #[test]
    fn per_rule_metrics_count_tp_fp_fn() {
        let results = vec![
            result("a", &["PF101", "PF201"], &["PF101", "PF102"]),
            result("b", &["PF101"], &["PF101"]),
            result("c", &[], &["PF101"]),
        ];
        let metrics = rule_metrics(&results);
        let pf101 = metrics_for(&metrics, "PF101");
        assert_eq!(
            (
                pf101.true_positives,
                pf101.false_positives,
                pf101.false_negatives
            ),
            (2, 1, 0)
        );
        assert!((pf101.precision.unwrap() - 2.0 / 3.0).abs() < f32::EPSILON);
        assert_eq!(pf101.recall, Some(1.0));
        let pf201 = metrics_for(&metrics, "PF201");
        assert_eq!(
            (
                pf201.true_positives,
                pf201.false_positives,
                pf201.false_negatives
            ),
            (0, 0, 1)
        );
    }

    #[test]
    fn per_rule_metrics_zero_division_is_none_not_zero_or_one() {
        let results = vec![
            result("a", &["PF201"], &[]), // expected, never fired
            result("b", &[], &["PF402"]), // fired, never expected
        ];
        let metrics = rule_metrics(&results);
        // Every known rule has a row, even with no signal at all.
        assert_eq!(metrics.len(), KNOWN_RULES.len());
        let silent = metrics_for(&metrics, "PF001");
        assert_eq!(silent.precision, None);
        assert_eq!(silent.recall, None);
        let missed = metrics_for(&metrics, "PF201");
        assert_eq!(missed.precision, None);
        assert_eq!(missed.recall, Some(0.0));
        let noisy = metrics_for(&metrics, "PF402");
        assert_eq!(noisy.precision, Some(0.0));
        assert_eq!(noisy.recall, None);
    }

    #[test]
    fn per_rule_metrics_append_unknown_rule_ids() {
        let results = vec![result("a", &["PF999"], &["PF999"])];
        let metrics = rule_metrics(&results);
        assert_eq!(metrics.len(), KNOWN_RULES.len() + 1);
        assert_eq!(metrics.last().unwrap().rule_id, "PF999");
    }

    fn fixture(json: serde_json::Value) -> Fixture {
        serde_json::from_value(json).expect("fixture parses")
    }

    #[test]
    fn validation_accepts_a_well_formed_fixture() {
        let fixture = fixture(serde_json::json!({
            "name": "ok",
            "files": [{"path": "src/app.py", "additions": 3}],
            "patches": {"src/app.py": "@@ -1 +1 @@\n+x = 1\n"},
            "expected_rule_ids": ["PF201"],
            "confirmed_rule_ids": ["PF201"],
            "utility_score": 4.0,
            "notes": "annotation context"
        }));
        assert!(validate_fixture(&fixture).is_empty());
    }

    #[test]
    fn validation_reports_each_error_class() {
        let fixture = fixture(serde_json::json!({
            "name": "  ",
            "files": [
                {"path": "src/app.py"},
                {"path": "src/app.py"},
                {"path": ""}
            ],
            "patches": {"src/other.py": "@@ -1 +1 @@\n+x = 1\n"},
            "expected_rule_ids": ["PF201", "PF201", "PF999"],
            "confirmed_rule_ids": ["PF101"],
            "utility_score": 7.5
        }));
        let errors = validate_fixture(&fixture).join("\n");
        for needle in [
            "name must not be empty",
            "duplicate path",
            "empty path",
            "duplicate rule id",
            "unknown rule id",
            "not in expected_rule_ids",
            "utility_score must be between 1 and 5",
            "not one of the changed files",
        ] {
            assert!(errors.contains(needle), "missing {needle:?} in:\n{errors}");
        }
    }

    #[test]
    fn validation_rejects_unknown_fields_and_missing_required_fields() {
        let typo = serde_json::from_value::<Fixture>(serde_json::json!({
            "name": "typo",
            "files": [{"path": "src/app.py"}],
            "expected_rules": ["PF201"]
        }));
        assert!(typo.is_err(), "unknown field must be an error");
        let missing = serde_json::from_value::<Fixture>(serde_json::json!({
            "files": [{"path": "src/app.py"}]
        }));
        assert!(missing.is_err(), "missing name must be an error");
    }

    #[test]
    fn check_fixtures_reports_every_file_and_duplicate_names() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("01.json"),
            r#"{"name":"dup","files":[{"path":"src/a.py"}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("02.json"),
            r#"{"name":"dup","files":[{"path":"src/b.py"}],"expected_rule_ids":["PF999"]}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("03.json"), "not json").unwrap();
        let report = check_fixtures(dir.path()).expect("check runs");
        assert!(!report.is_valid());
        assert_eq!(report.files.len(), 3);
        assert!(report.files[0].errors.is_empty(), "{report:?}");
        let second = report.files[1].errors.join("\n");
        assert!(second.contains("duplicate fixture name"), "{second}");
        assert!(second.contains("unknown rule id"), "{second}");
        assert!(
            report.files[2].errors[0].contains("parsing fixture"),
            "{report:?}"
        );
        // And eval refuses the set instead of publishing metrics over it.
        assert!(run(dir.path(), &Config::default(), false).is_err());
    }
}
