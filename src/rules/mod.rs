pub mod docs;
pub mod size;
pub mod terraform;
pub mod tests;

use crate::config::Config;
use crate::model::{AnalysisInput, Finding, Severity};
use regex::Regex;
use std::sync::OnceLock;

pub fn run(input: &AnalysisInput, config: &Config) -> Vec<Finding> {
    let mut findings = Vec::new();
    findings.extend(size::check(input, config));
    findings.extend(docs::check(input, config));
    findings.extend(tests::check(input, config));
    findings.extend(terraform::check(input, config));
    findings.extend(secrets_and_dependencies(input, config));

    findings.retain_mut(
        |finding| match config.rule_severity(&finding.rule_id, finding.severity) {
            Some(severity) => {
                finding.severity = severity;
                true
            }
            None => false,
        },
    );
    findings.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });
    findings
}

pub fn added_lines(patch: &str) -> impl Iterator<Item = &str> {
    patch
        .lines()
        .filter(|line| line.starts_with('+') && !line.starts_with("+++"))
        .map(|line| &line[1..])
}

fn secret_patterns() -> &'static Vec<(&'static str, Regex)> {
    static PATTERNS: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            ("AWS access key", r"\bAKIA[0-9A-Z]{16}\b"),
            ("GitHub token", r"\b(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}\b"),
            ("GitHub fine-grained token", r"\bgithub_pat_[A-Za-z0-9_]{30,}\b"),
            ("private key", r"-----BEGIN (RSA |EC |OPENSSH |PGP )?PRIVATE KEY-----"),
            ("Slack token", r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"),
            ("generic API key assignment", r#"(?i)\b(api[_-]?key|secret|password|passwd|access[_-]?token)\b\s*[:=]\s*["'][^"'\s]{12,}["']"#),
        ]
        .iter()
        .filter_map(|(name, pattern)| Regex::new(pattern).ok().map(|re| (*name, re)))
        .collect()
    })
}

fn looks_like_placeholder(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    [
        "example",
        "changeme",
        "change-me",
        "placeholder",
        "your-",
        "your_",
        "${",
        "os.environ",
        "getenv",
        "process.env",
        "redacted",
        "xxxx",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn secrets_and_dependencies(input: &AnalysisInput, _config: &Config) -> Vec<Finding> {
    let mut findings = Vec::new();

    let mut secret_evidence = Vec::new();
    for file in &input.files {
        if let Some(patch) = input.patches.get(&file.path) {
            for line in added_lines(patch) {
                if looks_like_placeholder(line) {
                    continue;
                }
                for (name, pattern) in secret_patterns() {
                    if pattern.is_match(line) {
                        // Evidence names the kind and file only, never the value.
                        secret_evidence.push(crate::model::Evidence::new(
                            file.path.clone(),
                            format!("possible {name} in added lines"),
                        ));
                        break;
                    }
                }
            }
        }
    }
    if !secret_evidence.is_empty() {
        findings.push(Finding {
            rule_id: "PF401".into(),
            severity: Severity::Risk,
            title: "Possible secret added in the diff".into(),
            evidence: secret_evidence,
            recommendation:
                "Remove the secret, rotate it if it was real, and load it from the environment or a secret manager."
                    .into(),
        });
    }

    let manifests = [
        "package.json",
        "pyproject.toml",
        "requirements.txt",
        "Cargo.toml",
        "go.mod",
        "Gemfile",
        "pom.xml",
        "build.gradle",
        "composer.json",
    ];
    let changed_manifests: Vec<_> = input
        .files
        .iter()
        .filter(|file| {
            let name = file.path.rsplit('/').next().unwrap_or(&file.path);
            manifests.contains(&name)
        })
        .collect();
    if !changed_manifests.is_empty() {
        findings.push(Finding {
            rule_id: "PF402".into(),
            severity: Severity::Info,
            title: "Dependency manifest changed".into(),
            evidence: changed_manifests
                .iter()
                .map(|file| {
                    crate::model::Evidence::new(
                        file.path.clone(),
                        "verify any new dependency: licence, maintenance and supply-chain risk",
                    )
                })
                .collect(),
            recommendation:
                "Call out new dependencies in the PR description and confirm they are needed."
                    .into(),
        });
    }
    findings
}

/// Redact likely secret values before text leaves the machine towards an LLM.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    for (_, pattern) in secret_patterns() {
        out = pattern.replace_all(&out, "[REDACTED]").into_owned();
    }
    out
}
