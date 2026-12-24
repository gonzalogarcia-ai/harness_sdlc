use crate::config::Config;
use crate::model::{AnalysisInput, Area, Evidence, Finding, Severity};

pub fn check(input: &AnalysisInput, config: &Config) -> Vec<Finding> {
    let mut findings = Vec::new();
    let docs_matcher = config.docs_matcher().ok();
    let docs_changed = input.files.iter().any(|file| {
        file.area == Area::Docs
            || docs_matcher
                .as_ref()
                .map(|matcher| matcher.is_match(&file.path))
                .unwrap_or(false)
    });

    let requiring: Vec<_> = input
        .files
        .iter()
        .filter(|file| {
            config
                .docs
                .require_for
                .iter()
                .any(|name| Area::from_name(name) == Some(file.area))
        })
        .collect();
    if !requiring.is_empty() && !docs_changed {
        findings.push(Finding {
            rule_id: "PF101".into(),
            severity: Severity::Warning,
            title: "Code changed without associated documentation".into(),
            evidence: requiring
                .iter()
                .take(5)
                .map(|file| {
                    Evidence::new(
                        file.path.clone(),
                        format!("{} change with no docs change in this PR", file.area),
                    )
                })
                .collect(),
            recommendation:
                "Update the relevant documentation, or state in the PR why none is needed.".into(),
        });
    }

    let visible = input
        .files
        .iter()
        .any(|file| matches!(file.area, Area::Backend | Area::Frontend | Area::Infra));
    let changelog_changed = input.files.iter().any(|file| {
        let name = file
            .path
            .rsplit('/')
            .next()
            .unwrap_or(&file.path)
            .to_ascii_lowercase();
        name.starts_with("changelog") || name.starts_with("changes") || name == "history.md"
    });
    if visible && !changelog_changed {
        findings.push(Finding {
            rule_id: "PF102".into(),
            severity: Severity::Info,
            title: "No changelog entry in this PR".into(),
            evidence: input
                .files
                .iter()
                .filter(|file| matches!(file.area, Area::Backend | Area::Frontend | Area::Infra))
                .take(3)
                .map(|file| Evidence::new(file.path.clone(), "user-visible area changed"))
                .collect(),
            recommendation:
                "Add a changelog entry if this project keeps one; disable PF102 otherwise.".into(),
        });
    }
    findings
}
