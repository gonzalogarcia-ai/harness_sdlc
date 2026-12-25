use crate::model::{Area, Report, Severity};
use std::collections::BTreeMap;

pub const MARKER: &str = "<!-- pr-preflight -->";

fn escape(text: &str) -> String {
    text.replace('|', "\\|")
}

pub fn reading_order(report: &Report) -> Vec<String> {
    if let Some(pack) = &report.context_pack {
        if !pack.reading_order.is_empty() {
            return pack.reading_order.clone();
        }
    }
    let risk_paths: Vec<String> = report
        .findings
        .iter()
        .filter(|finding| finding.severity == Severity::Risk)
        .flat_map(|finding| finding.evidence.iter().map(|e| e.path.clone()))
        .collect();
    let mut files: Vec<_> = report.files.iter().collect();
    files.sort_by(|a, b| {
        let a_risk = risk_paths.contains(&a.path);
        let b_risk = risk_paths.contains(&b.path);
        b_risk
            .cmp(&a_risk)
            .then_with(|| b.changed_lines().cmp(&a.changed_lines()))
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut order: Vec<String> = Vec::new();
    for file in files {
        if !order.contains(&file.path) {
            order.push(file.path.clone());
        }
        if order.len() == 5 {
            break;
        }
    }
    order
}

pub fn labels_for(report: &Report) -> Vec<String> {
    let mut labels = Vec::new();
    let has = |rule: &str| report.findings.iter().any(|f| f.rule_id == rule);
    if has("PF001") {
        labels.push("preflight:large".to_string());
    }
    if has("PF101") {
        labels.push("preflight:needs-docs".to_string());
    }
    if has("PF201") || has("PF202") {
        labels.push("preflight:needs-tests".to_string());
    }
    if report
        .findings
        .iter()
        .any(|finding| finding.severity == Severity::Risk)
    {
        labels.push("preflight:risk".to_string());
    }
    labels
}

pub fn to_markdown(report: &Report) -> String {
    let mut out = String::new();
    out.push_str(MARKER);
    out.push_str("\n## PR Preflight\n\n");

    if let Some(pack) = &report.context_pack {
        out.push_str(&format!("**Intención:** {}\n\n", escape(&pack.intent)));
    } else if let Some(title) = &report.pr.title {
        out.push_str(&format!("**Intención:** {}\n\n", escape(title)));
    }

    out.push_str(&format!(
        "**Tamaño:** {} líneas cambiadas en {} archivos",
        report.stats.changed_lines, report.stats.files
    ));
    if !report.stats.areas.is_empty() {
        out.push_str(&format!(" · {}", report.stats.areas.join(", ")));
    }
    out.push_str("\n\n");

    let order = reading_order(report);
    if !order.is_empty() {
        out.push_str("**Orden de lectura sugerido:** ");
        out.push_str(
            &order
                .iter()
                .map(|path| format!("`{path}`"))
                .collect::<Vec<_>>()
                .join(" → "),
        );
        out.push_str("\n\n");
    }

    if let Some(pack) = &report.context_pack {
        if !pack.change_groups.is_empty() {
            out.push_str("### Grupos de cambios\n\n");
            for group in &pack.change_groups {
                out.push_str(&format!("- **{}**", escape(&group.title)));
                if !group.summary.is_empty() {
                    out.push_str(&format!(": {}", escape(&group.summary)));
                }
                if !group.files.is_empty() {
                    out.push_str(&format!(
                        " ({})",
                        group
                            .files
                            .iter()
                            .map(|path| format!("`{path}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                out.push('\n');
            }
            out.push('\n');
        }
        if !pack.risks.is_empty() {
            out.push_str("### Riesgos señalados por el context pack\n\n");
            for risk in &pack.risks {
                out.push_str(&format!("- {}", escape(&risk.description)));
                if !risk.files.is_empty() {
                    out.push_str(&format!(
                        " ({})",
                        risk.files
                            .iter()
                            .map(|path| format!("`{path}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                out.push('\n');
            }
            out.push('\n');
        }
    }

    out.push_str("### Checks\n\n");
    if report.findings.is_empty() {
        out.push_str("- ✅ Sin hallazgos deterministas.\n");
    } else {
        for finding in &report.findings {
            out.push_str(&format!(
                "- {} **{}** {}\n",
                finding.severity.icon(),
                finding.rule_id,
                escape(&finding.title)
            ));
            for evidence in &finding.evidence {
                out.push_str(&format!(
                    "  - `{}`: {}\n",
                    evidence.path,
                    escape(&evidence.detail)
                ));
            }
            out.push_str(&format!(
                "  - Recomendación: {}\n",
                escape(&finding.recommendation)
            ));
        }
    }
    out.push('\n');

    if !report.suggested_reviewers.is_empty() {
        out.push_str("### Suggested reviewers\n\n");
        out.push_str("Según `CODEOWNERS` (sugerencia, sin asignar):\n\n");
        for reviewer in &report.suggested_reviewers {
            let shown: Vec<String> = reviewer
                .files
                .iter()
                .take(5)
                .map(|path| format!("`{path}`"))
                .collect();
            let mut line = format!(
                "- {} — {} archivo{}: {}",
                escape(&reviewer.owner),
                reviewer.files.len(),
                if reviewer.files.len() == 1 { "" } else { "s" },
                shown.join(", ")
            );
            if reviewer.files.len() > shown.len() {
                line.push_str(&format!(" y {} más", reviewer.files.len() - shown.len()));
            }
            out.push_str(&line);
            out.push('\n');
        }
        out.push('\n');
    }

    let questions: Vec<String> = report
        .context_pack
        .as_ref()
        .map(|pack| pack.open_questions.clone())
        .unwrap_or_default();
    if !questions.is_empty() {
        out.push_str("### Preguntas para el autor\n\n");
        for question in questions {
            out.push_str(&format!("- {}\n", escape(&question)));
        }
        out.push('\n');
    }

    if !report.files.is_empty() {
        let mut by_area: BTreeMap<Area, Vec<String>> = BTreeMap::new();
        for file in &report.files {
            by_area.entry(file.area).or_default().push(format!(
                "`{}` (+{} −{})",
                file.path, file.additions, file.deletions
            ));
        }
        out.push_str("<details>\n<summary>Archivos por área</summary>\n\n");
        for (area, files) in by_area {
            out.push_str(&format!("- **{}:** {}\n", area, files.join(", ")));
        }
        out.push_str("\n</details>\n\n");
    }

    for warning in &report.warnings {
        out.push_str(&format!("> ⚠️ {}\n\n", escape(warning)));
    }

    out.push_str(&format!(
        "<sub>Generado por PR Preflight · LLM: {} · etiqueta `preflight:skip` para desactivar</sub>\n",
        escape(&report.llm_status)
    ));
    out
}

pub fn to_json(report: &Report) -> anyhow::Result<String> {
    Ok(serde_json::to_string_pretty(report)?)
}
