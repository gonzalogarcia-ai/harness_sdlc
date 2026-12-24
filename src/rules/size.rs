use crate::config::Config;
use crate::model::{AnalysisInput, Area, Evidence, Finding, Severity};

pub fn check(input: &AnalysisInput, config: &Config) -> Vec<Finding> {
    let mut findings = Vec::new();
    let ignore = config.ignore_matcher().ok();
    let counted: Vec<_> = input
        .files
        .iter()
        .filter(|file| {
            !ignore
                .as_ref()
                .map(|matcher| matcher.is_match(&file.path))
                .unwrap_or(false)
        })
        .collect();
    let lines: u32 = counted.iter().map(|f| f.changed_lines()).sum();

    if lines > config.size.max_changed_lines || counted.len() > config.size.max_changed_files {
        let mut largest: Vec<_> = counted.clone();
        largest.sort_by_key(|f| std::cmp::Reverse(f.changed_lines()));
        findings.push(Finding {
            rule_id: "PF001".into(),
            severity: Severity::Warning,
            title: format!(
                "Large PR: {lines} changed lines in {} files (thresholds: {} lines, {} files)",
                counted.len(),
                config.size.max_changed_lines,
                config.size.max_changed_files
            ),
            evidence: largest
                .iter()
                .take(5)
                .map(|file| {
                    Evidence::new(
                        file.path.clone(),
                        format!("{} changed lines", file.changed_lines()),
                    )
                })
                .collect(),
            recommendation:
                "Consider splitting by change group so each PR can be reviewed in one sitting."
                    .into(),
        });
    }

    let code_areas = [Area::Backend, Area::Frontend, Area::Infra];
    let present: Vec<Area> = code_areas
        .iter()
        .copied()
        .filter(|area| counted.iter().any(|file| file.area == *area))
        .collect();
    if present.len() >= 2 {
        findings.push(Finding {
            rule_id: "PF002".into(),
            severity: Severity::Warning,
            title: format!(
                "Mixed scope: touches {}",
                present
                    .iter()
                    .map(|area| area.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            evidence: present
                .iter()
                .filter_map(|area| {
                    counted.iter().find(|file| file.area == *area).map(|file| {
                        Evidence::new(file.path.clone(), format!("{} change", area.as_str()))
                    })
                })
                .collect(),
            recommendation:
                "If these changes are independent, split them into separate PRs per area.".into(),
        });
    }
    findings
}
