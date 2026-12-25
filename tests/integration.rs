use pr_preflight::config::Config;
use pr_preflight::eval;
use pr_preflight::git;
use pr_preflight::github::{find_summary_comment, IssueComment};
use pr_preflight::llm::{generate_context_pack, mock::MockLlmClient, parse_context_pack};
use pr_preflight::model::{AnalysisInput, ChangedFile, DiffStats, PrMetadata, Report};
use pr_preflight::report;
use pr_preflight::rules;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

fn file(path: &str, additions: u32, deletions: u32) -> ChangedFile {
    let config = Config::default();
    ChangedFile {
        path: path.to_string(),
        old_path: None,
        status: Default::default(),
        additions,
        deletions,
        is_binary: false,
        area: config.classify(path),
    }
}

fn input(files: Vec<ChangedFile>, patches: BTreeMap<String, String>) -> AnalysisInput {
    AnalysisInput {
        pr: PrMetadata {
            title: Some("Test PR".into()),
            ..Default::default()
        },
        files,
        patches,
    }
}

fn rule_ids(input: &AnalysisInput) -> Vec<String> {
    rules::run(input, &Config::default())
        .iter()
        .map(|finding| finding.rule_id.clone())
        .collect()
}

#[test]
fn terraform_risks_are_detected_from_added_lines_only() {
    let mut patches = BTreeMap::new();
    patches.insert(
        "terraform/iam.tf".to_string(),
        "@@ -1,2 +1,2 @@\n-  actions = [\"*\"]\n+  actions = [\"s3:GetObject\"]\n".to_string(),
    );
    let ids = rule_ids(&input(vec![file("terraform/iam.tf", 1, 1)], patches));
    assert!(
        !ids.contains(&"PF301".to_string()),
        "removed lines must not trigger: {ids:?}"
    );

    let mut patches = BTreeMap::new();
    patches.insert(
        "terraform/iam.tf".to_string(),
        "@@ -1,1 +1,2 @@\n+  cidr_blocks = [\"0.0.0.0/0\"]\n".to_string(),
    );
    let ids = rule_ids(&input(vec![file("terraform/iam.tf", 1, 0)], patches));
    assert!(ids.contains(&"PF302".to_string()), "{ids:?}");
}

#[test]
fn secret_evidence_never_contains_the_value() {
    let mut patches = BTreeMap::new();
    patches.insert(
        "src/app.py".to_string(),
        "@@ -1,1 +1,2 @@\n+api_key = \"sk-live-1234567890abcdef\"\n".to_string(),
    );
    let findings = rules::run(
        &input(vec![file("src/app.py", 1, 0)], patches),
        &Config::default(),
    );
    let secret = findings
        .iter()
        .find(|f| f.rule_id == "PF401")
        .expect("PF401");
    let rendered = format!("{secret:?}");
    assert!(!rendered.contains("sk-live"), "secret leaked into evidence");
}

#[test]
fn rules_can_be_disabled_and_reseveritised() {
    let mut config = Config::default();
    config
        .rules
        .insert("PF102".into(), pr_preflight::config::RuleSetting::Off);
    config
        .rules
        .insert("PF201".into(), pr_preflight::config::RuleSetting::Risk);
    let findings = rules::run(
        &input(vec![file("src/orders.py", 3, 1)], BTreeMap::new()),
        &config,
    );
    assert!(!findings.iter().any(|f| f.rule_id == "PF102"));
    let pf201 = findings
        .iter()
        .find(|f| f.rule_id == "PF201")
        .expect("PF201");
    assert_eq!(pf201.severity, pr_preflight::model::Severity::Risk);
}

#[test]
fn context_pack_citations_are_validated_against_the_diff() {
    let analysis = input(vec![file("src/orders.py", 3, 1)], BTreeMap::new());
    let raw = r#"{
        "intent": "Change orders",
        "change_groups": [{"title": "Orders", "files": ["src/orders.py", "src/invented.py"], "summary": "x"}],
        "reading_order": ["src/invented.py", "src/orders.py"],
        "risks": [{"description": "Risk", "files": ["src/orders.py"]}],
        "open_questions": [],
        "docs_impact": [],
        "confidence": "high"
    }"#;
    let (pack, validation) = parse_context_pack(raw, &analysis).expect("valid pack");
    assert_eq!(validation.invalid_citations, 2);
    assert_eq!(pack.reading_order, vec!["src/orders.py".to_string()]);
    assert_eq!(
        pack.change_groups[0].files,
        vec!["src/orders.py".to_string()]
    );
}

#[test]
fn context_pack_retries_once_after_invalid_json() {
    let analysis = input(vec![file("src/orders.py", 3, 1)], BTreeMap::new());
    let mock = MockLlmClient::new(vec![
        "not json".to_string(),
        r#"{"intent":"Change orders","change_groups":[],"reading_order":["src/orders.py"],"risks":[],"open_questions":[],"docs_impact":[],"confidence":"low"}"#.to_string(),
    ]);
    let (pack, _) =
        generate_context_pack(&mock, &analysis, &[], &Config::default()).expect("retry succeeds");
    assert_eq!(pack.intent, "Change orders");
    assert_eq!(mock.calls.borrow().len(), 2);
}

#[test]
fn summary_comment_is_found_by_marker() {
    let comments = vec![
        IssueComment {
            id: 1,
            body: Some("looks good".into()),
        },
        IssueComment {
            id: 2,
            body: Some(format!("{}\n## PR Preflight", report::MARKER)),
        },
    ];
    assert_eq!(find_summary_comment(&comments), Some(2));
}

#[test]
fn markdown_report_has_marker_and_checks() {
    let analysis = input(vec![file("src/orders.py", 3, 1)], BTreeMap::new());
    let findings = rules::run(&analysis, &Config::default());
    let report = Report {
        schema_version: 1,
        generated_at_unix: 0,
        diff_fingerprint: "abc".into(),
        pr: analysis.pr.clone(),
        stats: DiffStats::from_files(&analysis.files),
        files: analysis.files.clone(),
        findings,
        suggested_reviewers: Vec::new(),
        context_pack: None,
        llm_status: "disabled".into(),
        warnings: Vec::new(),
    };
    let markdown = report::to_markdown(&report);
    assert!(markdown.starts_with(report::MARKER));
    assert!(markdown.contains("PF201"));
    let json = report::to_json(&report).expect("json");
    assert!(json.contains("\"schema_version\": 1"));
}

#[test]
fn eval_fixtures_match_expectations() {
    let summary =
        eval::run(Path::new("fixtures/prs"), &Config::default(), true).expect("eval runs");
    assert_eq!(summary.fixtures, 12);
    assert!(summary.mean_precision > 0.99, "{summary:?}");
    assert!(summary.mean_recall > 0.99, "{summary:?}");
    // The terraform fixture deliberately cites one invented file.
    assert_eq!(summary.total_invalid_citations, 1);
    // Every known rule fires in at least one fixture, with no false alarms.
    assert_eq!(summary.rule_metrics.len(), 11);
    for metrics in &summary.rule_metrics {
        assert!(
            metrics.true_positives >= 1,
            "{} never fires in the fixture set",
            metrics.rule_id
        );
        assert_eq!(metrics.false_positives, 0, "{metrics:?}");
        assert_eq!(metrics.false_negatives, 0, "{metrics:?}");
        assert_eq!(metrics.precision, Some(1.0), "{metrics:?}");
        assert_eq!(metrics.recall, Some(1.0), "{metrics:?}");
    }
    // Several fixtures are clean cases expecting silence.
    let silent = summary
        .results
        .iter()
        .filter(|result| result.expected.is_empty() && result.actual.is_empty())
        .count();
    assert!(silent >= 4, "only {silent} silent fixtures");
}

#[test]
fn eval_fixture_set_passes_validation() {
    let report = eval::check_fixtures(Path::new("fixtures/prs")).expect("check runs");
    assert!(report.is_valid(), "{}", eval::render_check_report(&report));
    assert_eq!(report.files.len(), 12);
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

#[test]
fn diff_analysis_handles_renames_binaries_and_spaces() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "test@example.com"]);
    git(root, &["config", "user.name", "Test"]);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/old name.py"),
        (0..20)
            .map(|i| format!("value_{i} = {i}\n"))
            .collect::<String>(),
    )
    .unwrap();
    std::fs::write(root.join("logo.bin"), [0u8, 1, 2, 3]).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "initial"]);
    git(root, &["checkout", "-qb", "feature"]);
    git(root, &["mv", "src/old name.py", "src/new name.py"]);
    std::fs::write(
        root.join("src/new name.py"),
        (0..20)
            .map(|i| format!("value_{i} = {}\n", if i == 0 { 99 } else { i }))
            .collect::<String>(),
    )
    .unwrap();
    std::fs::write(root.join("logo.bin"), [0u8, 9, 9, 9, 9]).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "change"]);

    let config = Config::default();
    let (base_sha, files) =
        git::changed_files(root, "main", "feature", &config).expect("diff analysed");
    let renamed = files
        .iter()
        .find(|f| f.path == "src/new name.py")
        .expect("renamed file present");
    assert_eq!(renamed.old_path.as_deref(), Some("src/old name.py"));
    let binary = files
        .iter()
        .find(|f| f.path == "logo.bin")
        .expect("binary present");
    assert!(binary.is_binary);
    let patches = git::patches(root, &base_sha, "feature", &files);
    assert!(patches.contains_key("src/new name.py"));
    assert!(!patches.contains_key("logo.bin"));
}

#[test]
fn suggested_reviewers_flow_from_codeowners_to_report() {
    use pr_preflight::reviewers::{suggest, Codeowners};

    // CODEOWNERS in .github/, the middle GitHub location.
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir_all(root.join(".github")).unwrap();
    std::fs::write(
        root.join(".github/CODEOWNERS"),
        "* @alice\nsrc/ @bob\nterraform/ @org/infra\n",
    )
    .unwrap();
    let codeowners = Codeowners::load(root)
        .expect("load")
        .expect("CODEOWNERS present");

    let mut config = Config::default();
    config.reviewers.exclude = vec!["@bob".to_string()];
    let files = vec![
        file("src/main.rs", 3, 1),
        file("terraform/main.tf", 2, 0),
        file("README.md", 1, 0),
    ];
    // bob excluded by config, alice is the author: only the infra team.
    let suggestions = suggest(
        &codeowners,
        &files,
        config.reviewers.max,
        &config.reviewers.exclude,
        Some("alice"),
    );
    assert_eq!(suggestions.len(), 1);
    assert_eq!(suggestions[0].owner, "@org/infra");
    assert_eq!(suggestions[0].files, ["terraform/main.tf"]);

    let analysis = input(files, BTreeMap::new());
    let report = Report {
        schema_version: 1,
        generated_at_unix: 0,
        diff_fingerprint: "abc".into(),
        pr: analysis.pr.clone(),
        stats: DiffStats::from_files(&analysis.files),
        files: analysis.files.clone(),
        findings: Vec::new(),
        suggested_reviewers: suggestions,
        context_pack: None,
        llm_status: "disabled".into(),
        warnings: Vec::new(),
    };
    let markdown = report::to_markdown(&report);
    assert!(markdown.contains("### Suggested reviewers"), "{markdown}");
    assert!(markdown.contains("@org/infra"), "{markdown}");
    let json = report::to_json(&report).expect("json");
    assert!(json.contains("\"suggested_reviewers\""), "{json}");
    assert!(json.contains("\"@org/infra\""), "{json}");

    // No suggestions: section omitted, JSON field still present and empty.
    let empty = Report {
        suggested_reviewers: Vec::new(),
        ..report
    };
    assert!(!report::to_markdown(&empty).contains("Suggested reviewers"));
    assert!(report::to_json(&empty)
        .expect("json")
        .contains("\"suggested_reviewers\": []"));
}

#[test]
fn reviewers_config_is_validated() {
    let mut config = Config::default();
    assert!(config.validate().is_ok());
    config.reviewers.max = 0;
    assert!(config.validate().is_err());
    config.reviewers.max = 3;
    config.reviewers.exclude = vec!["not an owner".to_string()];
    assert!(config.validate().is_err());
    config.reviewers.exclude = vec!["@org/team".to_string(), "bare-user".to_string()];
    assert!(config.validate().is_ok());
}
