use crate::config::{is_test_path, Config};
use crate::model::{AnalysisInput, Evidence, Finding, Severity};

fn stem(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.split('.').next().unwrap_or(file).to_ascii_lowercase()
}

fn associated_test_exists(module: &str, changed_paths: &[String]) -> bool {
    let module_stem = stem(module);
    changed_paths.iter().any(|path| {
        let lower = path.to_ascii_lowercase();
        is_test_path(&lower) && lower.contains(&module_stem)
    })
}

pub fn check(input: &AnalysisInput, _config: &Config) -> Vec<Finding> {
    let mut findings = Vec::new();
    let changed_paths: Vec<String> = input.files.iter().map(|f| f.path.clone()).collect();

    let python_without_tests: Vec<_> = input
        .files
        .iter()
        .filter(|file| {
            let lower = file.path.to_ascii_lowercase();
            lower.ends_with(".py")
                && !is_test_path(&lower)
                && !lower.ends_with("__init__.py")
                && !associated_test_exists(&file.path, &changed_paths)
        })
        .collect();
    if !python_without_tests.is_empty() {
        findings.push(Finding {
            rule_id: "PF201".into(),
            severity: Severity::Warning,
            title: "Python module changed without an associated test change".into(),
            evidence: python_without_tests
                .iter()
                .take(8)
                .map(|file| Evidence::new(file.path.clone(), "no matching test file in this PR"))
                .collect(),
            recommendation:
                "Add or update the associated test, or explain why existing coverage is enough."
                    .into(),
        });
    }

    let react_without_tests: Vec<_> = input
        .files
        .iter()
        .filter(|file| {
            let lower = file.path.to_ascii_lowercase();
            (lower.ends_with(".tsx") || lower.ends_with(".jsx"))
                && !is_test_path(&lower)
                && !associated_test_exists(&file.path, &changed_paths)
        })
        .collect();
    if !react_without_tests.is_empty() {
        findings.push(Finding {
            rule_id: "PF202".into(),
            severity: Severity::Warning,
            title: "React component changed without an associated test change".into(),
            evidence: react_without_tests
                .iter()
                .take(8)
                .map(|file| Evidence::new(file.path.clone(), "no matching test file in this PR"))
                .collect(),
            recommendation:
                "Add or update the component test, or explain why existing coverage is enough."
                    .into(),
        });
    }
    findings
}
