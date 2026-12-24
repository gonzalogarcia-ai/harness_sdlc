use crate::config::Config;
use crate::llm::{generate_context_pack, mock::MockLlmClient};
use crate::model::{AnalysisInput, ChangedFile, PrMetadata};
use crate::rules;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Deserialize)]
pub struct Fixture {
    pub name: String,
    #[serde(default)]
    pub pr: PrMetadata,
    pub files: Vec<ChangedFile>,
    #[serde(default)]
    pub patches: BTreeMap<String, String>,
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

#[derive(Debug, Clone, Serialize)]
pub struct EvalSummary {
    pub fixtures: usize,
    pub mean_precision: f32,
    pub mean_recall: f32,
    pub mean_utility: Option<f32>,
    pub total_invalid_citations: usize,
    pub results: Vec<FixtureResult>,
}

pub fn load_fixtures(path: &Path) -> Result<Vec<Fixture>> {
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
    files
        .iter()
        .map(|file| {
            let text = std::fs::read_to_string(file)
                .with_context(|| format!("reading {}", file.display()))?;
            serde_json::from_str(&text)
                .with_context(|| format!("parsing fixture {}", file.display()))
        })
        .collect()
}

fn ratio(numerator: usize, denominator: usize) -> f32 {
    if denominator == 0 {
        1.0
    } else {
        numerator as f32 / denominator as f32
    }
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
        results,
    })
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
    out
}
