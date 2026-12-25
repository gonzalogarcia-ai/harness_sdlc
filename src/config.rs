use crate::model::{Area, Mode, Severity};
use anyhow::{anyhow, Context, Result};
use globset::{GlobBuilder, GlobMatcher};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const KNOWN_RULES: &[&str] = &[
    "PF001", "PF002", "PF101", "PF102", "PF201", "PF202", "PF301", "PF302", "PF303", "PF401",
    "PF402",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSetting {
    Off,
    Info,
    Warning,
    Risk,
}

impl RuleSetting {
    pub fn severity(self) -> Option<Severity> {
        match self {
            Self::Off => None,
            Self::Info => Some(Severity::Info),
            Self::Warning => Some(Severity::Warning),
            Self::Risk => Some(Severity::Risk),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SizeConfig {
    pub max_changed_lines: u32,
    pub max_changed_files: usize,
    pub ignore: Vec<String>,
}

impl Default for SizeConfig {
    fn default() -> Self {
        Self {
            max_changed_lines: 400,
            max_changed_files: 20,
            ignore: [
                "**/package-lock.json",
                "**/yarn.lock",
                "**/pnpm-lock.yaml",
                "**/Cargo.lock",
                "**/poetry.lock",
                "**/*.snap",
                "vendor/**",
                "node_modules/**",
                "target/**",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DocsConfig {
    pub paths: Vec<String>,
    pub require_for: Vec<String>,
}

impl Default for DocsConfig {
    fn default() -> Self {
        Self {
            paths: vec!["docs/**".into(), "*.md".into(), "README*".into()],
            require_for: vec!["backend".into(), "infra".into()],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LlmConfig {
    pub enabled: bool,
    pub max_diff_chars: usize,
    pub model: Option<String>,
    pub base_url: Option<String>,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_diff_chars: 60_000,
            model: None,
            base_url: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LabelsConfig {
    pub enabled: bool,
}

impl Default for LabelsConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Suggested reviewers from `CODEOWNERS` (spec 001). Suggestion only:
/// nothing is ever requested or assigned on GitHub.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReviewersConfig {
    pub enabled: bool,
    /// Maximum number of reviewers suggested.
    pub max: usize,
    /// Owners never suggested (`@user`, `@org/team` or email).
    pub exclude: Vec<String>,
}

impl Default for ReviewersConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max: 3,
            exclude: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub size: SizeConfig,
    pub areas: BTreeMap<String, Vec<String>>,
    pub rules: BTreeMap<String, RuleSetting>,
    pub docs: DocsConfig,
    pub llm: LlmConfig,
    pub labels: LabelsConfig,
    pub reviewers: ReviewersConfig,
    /// `comment` (default) writes the summary comment and labels; `shadow`
    /// produces the report only. See docs/shadow-mode.md.
    pub mode: Mode,
}

impl Default for Config {
    fn default() -> Self {
        let mut areas = BTreeMap::new();
        areas.insert(
            "backend".to_string(),
            vec!["src/**".into(), "app/**".into(), "backend/**".into()],
        );
        areas.insert(
            "frontend".to_string(),
            vec!["web/**".into(), "frontend/**".into(), "client/**".into()],
        );
        areas.insert(
            "infra".to_string(),
            vec!["terraform/**".into(), "infra/**".into(), "**/*.tf".into()],
        );
        areas.insert("docs".to_string(), vec!["docs/**".into(), "*.md".into()]);
        areas.insert(
            "tests".to_string(),
            vec!["tests/**".into(), "**/__tests__/**".into()],
        );
        Self {
            version: 1,
            size: SizeConfig::default(),
            areas,
            rules: BTreeMap::new(),
            docs: DocsConfig::default(),
            llm: LlmConfig::default(),
            labels: LabelsConfig::default(),
            reviewers: ReviewersConfig::default(),
            mode: Mode::default(),
        }
    }
}

pub struct LoadedConfig {
    pub config: Config,
    pub path: Option<PathBuf>,
    pub warnings: Vec<String>,
}

impl Config {
    pub fn load(repo: &Path, explicit: Option<&Path>) -> Result<LoadedConfig> {
        let candidate = explicit
            .map(Path::to_path_buf)
            .unwrap_or_else(|| repo.join(".pr-preflight.yml"));
        if !candidate.exists() {
            if explicit.is_some() {
                return Err(anyhow!(
                    "configuration file not found: {}",
                    candidate.display()
                ));
            }
            return Ok(LoadedConfig {
                config: Self::default(),
                path: None,
                warnings: Vec::new(),
            });
        }
        match Self::load_strict(&candidate) {
            Ok(config) => Ok(LoadedConfig {
                config,
                path: Some(candidate),
                warnings: Vec::new(),
            }),
            Err(err) if explicit.is_none() => Ok(LoadedConfig {
                config: Self::default(),
                path: Some(candidate),
                warnings: vec![format!(
                    "Invalid .pr-preflight.yml, using defaults: {err:#}"
                )],
            }),
            Err(err) => Err(err),
        }
    }

    pub fn load_strict(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let config: Self = serde_yaml_ng::from_str(&text)
            .with_context(|| format!("parsing {}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != 1 {
            return Err(anyhow!(
                "version must be 1, got {} (accepted values: 1)",
                self.version
            ));
        }
        if self.size.max_changed_lines == 0 {
            return Err(anyhow!("size.max_changed_lines must be greater than 0"));
        }
        if self.size.max_changed_files == 0 {
            return Err(anyhow!("size.max_changed_files must be greater than 0"));
        }
        if self.llm.max_diff_chars < 1_000 {
            return Err(anyhow!(
                "llm.max_diff_chars must be at least 1000, got {}",
                self.llm.max_diff_chars
            ));
        }
        for rule in self.rules.keys() {
            if !KNOWN_RULES.contains(&rule.as_str()) {
                return Err(anyhow!(
                    "unknown rule {rule} in rules (known rules: {})",
                    KNOWN_RULES.join(", ")
                ));
            }
        }
        for area in self.areas.keys() {
            if Area::from_name(area).is_none() {
                return Err(anyhow!(
                    "unknown area {area} in areas (accepted: backend, frontend, infra, docs, tests, other)"
                ));
            }
        }
        for area in &self.docs.require_for {
            if Area::from_name(area).is_none() {
                return Err(anyhow!(
                    "unknown area {area} in docs.require_for (accepted: backend, frontend, infra, docs, tests, other)"
                ));
            }
        }
        if self.reviewers.max == 0 {
            return Err(anyhow!(
                "reviewers.max must be at least 1 (use reviewers.enabled: false to turn suggestions off)"
            ));
        }
        for owner in &self.reviewers.exclude {
            // Bare usernames/teams are accepted too; matching ignores `@`.
            if !crate::reviewers::is_valid_owner(owner.trim())
                && !crate::reviewers::is_valid_owner(&format!("@{}", owner.trim()))
            {
                return Err(anyhow!(
                    "invalid owner {owner:?} in reviewers.exclude (expected @user, @org/team or an email)"
                ));
            }
        }
        // Compile every glob once here so typos fail config check, not analysis.
        let _ = self.ignore_matcher()?;
        let _ = self.docs_matcher()?;
        for patterns in self.areas.values() {
            compile_globs(patterns)?;
        }
        Ok(())
    }

    pub fn rule_severity(&self, rule_id: &str, default: Severity) -> Option<Severity> {
        match self.rules.get(rule_id) {
            Some(setting) => setting.severity(),
            None => Some(default),
        }
    }

    pub fn ignore_matcher(&self) -> Result<PathMatcher> {
        PathMatcher::new(&self.size.ignore)
    }

    pub fn docs_matcher(&self) -> Result<PathMatcher> {
        PathMatcher::new(&self.docs.paths)
    }

    pub fn classify(&self, path: &str) -> Area {
        // Explicit configuration wins, in a stable priority order.
        for name in ["tests", "docs", "infra", "frontend", "backend", "other"] {
            if let Some(patterns) = self.areas.get(name) {
                if let Ok(matcher) = PathMatcher::new(patterns) {
                    if matcher.is_match(path) {
                        if let Some(area) = Area::from_name(name) {
                            // A broad src/** backend pattern must not swallow
                            // obvious frontend/test/docs files.
                            if area == Area::Backend {
                                let heuristic = heuristic_area(path);
                                if matches!(
                                    heuristic,
                                    Area::Frontend | Area::Tests | Area::Docs | Area::Infra
                                ) {
                                    return heuristic;
                                }
                            }
                            return area;
                        }
                    }
                }
            }
        }
        heuristic_area(path)
    }
}

pub fn heuristic_area(path: &str) -> Area {
    let lower = path.to_ascii_lowercase();
    let file = lower.rsplit('/').next().unwrap_or(&lower);
    if is_test_path(&lower) {
        return Area::Tests;
    }
    if lower.starts_with("docs/")
        || lower.contains("/docs/")
        || file.ends_with(".md")
        || file.ends_with(".mdx")
        || file.ends_with(".rst")
    {
        return Area::Docs;
    }
    if file.ends_with(".tf")
        || file.ends_with(".tfvars")
        || lower.starts_with("terraform/")
        || lower.contains("/terraform/")
        || lower.starts_with("infra/")
        || lower.contains("/infra/")
        || file == "dockerfile"
        || file.starts_with("docker-compose")
    {
        return Area::Infra;
    }
    if [".tsx", ".jsx", ".css", ".scss", ".vue", ".svelte"]
        .iter()
        .any(|ext| file.ends_with(ext))
        || lower.starts_with("web/")
        || lower.starts_with("frontend/")
        || lower.contains("/frontend/")
    {
        return Area::Frontend;
    }
    if [
        ".py", ".rs", ".go", ".java", ".kt", ".rb", ".php", ".cs", ".ts", ".js",
    ]
    .iter()
    .any(|ext| file.ends_with(ext))
        || lower.starts_with("src/")
        || lower.starts_with("app/")
        || lower.starts_with("backend/")
    {
        return Area::Backend;
    }
    Area::Other
}

pub fn is_test_path(lower_path: &str) -> bool {
    let file = lower_path.rsplit('/').next().unwrap_or(lower_path);
    lower_path.starts_with("tests/")
        || lower_path.contains("/tests/")
        || lower_path.contains("/__tests__/")
        || file.starts_with("test_")
        || file.ends_with("_test.py")
        || file.ends_with("_test.go")
        || file.contains(".test.")
        || file.contains(".spec.")
        || file.ends_with("test.java")
        || file.ends_with("tests.java")
}

fn compile_globs(patterns: &[String]) -> Result<Vec<GlobMatcher>> {
    patterns
        .iter()
        .map(|pattern| {
            GlobBuilder::new(pattern)
                .literal_separator(true)
                .build()
                .map(|glob| glob.compile_matcher())
                .map_err(|err| anyhow!("invalid glob pattern {pattern:?}: {err}"))
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct PathMatcher {
    matchers: Vec<GlobMatcher>,
}

impl PathMatcher {
    pub fn new(patterns: &[String]) -> Result<Self> {
        Ok(Self {
            matchers: compile_globs(patterns)?,
        })
    }
    pub fn is_match(&self, path: &str) -> bool {
        self.matchers.iter().any(|m| m.is_match(path))
    }
}
