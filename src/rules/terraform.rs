use crate::config::Config;
use crate::model::{AnalysisInput, Evidence, Finding, Severity};
use crate::rules::added_lines;
use regex::Regex;
use std::sync::OnceLock;

fn patterns() -> &'static Vec<(&'static str, Severity, &'static str, Regex)> {
    static PATTERNS: OnceLock<Vec<(&'static str, Severity, &'static str, Regex)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            (
                "PF301",
                Severity::Risk,
                "IAM wildcard permission",
                r#"(?i)["']?(Action|actions|Resource|resources)["']?\s*[:=]\s*(\[\s*)?["']\*["']"#,
            ),
            (
                "PF301",
                Severity::Risk,
                "IAM wildcard principal",
                r#"(?i)["']?(Principal|principals)["']?\s*[:=]\s*(\{\s*AWS\s*=\s*)?(\[\s*)?["']\*["']"#,
            ),
            (
                "PF302",
                Severity::Risk,
                "public network exposure",
                r"\b(0\.0\.0\.0/0|::/0)\b",
            ),
            (
                "PF302",
                Severity::Risk,
                "public storage access",
                r#"(?i)(acl\s*=\s*["']public-read(-write)?["']|block_public_(acls|policy)\s*=\s*false|publicly_accessible\s*=\s*true)"#,
            ),
            (
                "PF303",
                Severity::Warning,
                "backend, provider or version change",
                r#"(?i)^\s*(backend\s+"|required_version\s*=|required_providers\s*\{|provider\s+"|version\s*=\s*")"#,
            ),
        ]
        .iter()
        .filter_map(|(id, severity, title, pattern)| {
            Regex::new(pattern)
                .ok()
                .map(|re| (*id, *severity, *title, re))
        })
        .collect()
    })
}

pub fn check(input: &AnalysisInput, _config: &Config) -> Vec<Finding> {
    let mut by_rule: Vec<Finding> = Vec::new();
    for file in &input.files {
        let lower = file.path.to_ascii_lowercase();
        if !(lower.ends_with(".tf") || lower.ends_with(".tfvars")) {
            continue;
        }
        let Some(patch) = input.patches.get(&file.path) else {
            continue;
        };
        for line in added_lines(patch) {
            let trimmed = line.trim();
            if trimmed.starts_with('#') || trimmed.starts_with("//") {
                continue;
            }
            for (rule_id, severity, title, pattern) in patterns() {
                if pattern.is_match(line) {
                    let evidence = Evidence::new(file.path.clone(), (*title).to_string());
                    if let Some(existing) = by_rule
                        .iter_mut()
                        .find(|finding| finding.rule_id == *rule_id)
                    {
                        if !existing.evidence.contains(&evidence) {
                            existing.evidence.push(evidence);
                        }
                    } else {
                        by_rule.push(Finding {
                            rule_id: (*rule_id).into(),
                            severity: *severity,
                            title: match *rule_id {
                                "PF301" => "Terraform IAM wildcard permission".into(),
                                "PF302" => "Terraform public exposure".into(),
                                _ => "Terraform backend, provider or version change".into(),
                            },
                            evidence: vec![evidence],
                            recommendation: match *rule_id {
                                "PF301" => {
                                    "Scope actions and resources to the minimum needed.".into()
                                }
                                "PF302" => {
                                    "Confirm this exposure is intentional and documented.".into()
                                }
                                _ => {
                                    "Add a migration or upgrade note to the PR description.".into()
                                }
                            },
                        });
                    }
                }
            }
        }
    }
    by_rule
}
