use crate::config::Config;
use crate::eval;
use crate::git;
use crate::github::GitHubClient;
use crate::llm::{generate_context_pack, http::HttpLlmClient, recorded::RecordedLlmClient};
use crate::model::{
    AnalysisInput, DiffStats, LlmProviderKind, Mode, PrMetadata, Report, RunMetadata,
};
use crate::report;
use crate::reviewers;
use crate::rules;
use anyhow::{anyhow, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Parser)]
#[command(
    name = "pr-preflight",
    version,
    about = "Prepare a GitHub pull request for human review"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Analyse the diff between two refs and render a report.
    Analyze(Box<AnalyzeArgs>),
    /// Validate .pr-preflight.yml.
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Run the evaluation harness over fixture PRs.
    Eval(EvalArgs),
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    Check {
        /// Repository root containing .pr-preflight.yml.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// Explicit configuration file.
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Format {
    Markdown,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ModeArg {
    Comment,
    Shadow,
}

impl From<ModeArg> for Mode {
    fn from(arg: ModeArg) -> Self {
        match arg {
            ModeArg::Comment => Mode::Comment,
            ModeArg::Shadow => Mode::Shadow,
        }
    }
}

/// The CLI flag wins over configuration, in both directions.
pub fn resolve_mode(config_mode: Mode, flag: Option<ModeArg>) -> Mode {
    flag.map(Mode::from).unwrap_or(config_mode)
}

/// A GitHub write a run may perform. Shadow mode plans none of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitHubWrite {
    SummaryComment,
    Labels,
}

/// The single source of truth for GitHub writes: `analyze` executes exactly
/// this list, so shadow mode performing zero writes is testable offline.
pub fn planned_github_writes(
    mode: Mode,
    post_comment: bool,
    apply_labels: bool,
    labels_enabled: bool,
) -> Vec<GitHubWrite> {
    if mode == Mode::Shadow {
        return Vec::new();
    }
    let mut writes = Vec::new();
    if post_comment {
        writes.push(GitHubWrite::SummaryComment);
    }
    if apply_labels && labels_enabled {
        writes.push(GitHubWrite::Labels);
    }
    writes
}

#[derive(Debug, Args)]
pub struct AnalyzeArgs {
    /// Repository root.
    #[arg(long, default_value = ".")]
    pub repo: PathBuf,
    /// Base ref (branch, tag or SHA).
    #[arg(long)]
    pub base: String,
    /// Head ref (branch, tag or SHA).
    #[arg(long, default_value = "HEAD")]
    pub head: String,
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    pub format: Format,
    /// Write the report to this file instead of stdout.
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Also write the JSON report to this file.
    #[arg(long)]
    pub json_output: Option<PathBuf>,
    /// Explicit configuration file (defaults to <repo>/.pr-preflight.yml).
    #[arg(long)]
    pub config: Option<PathBuf>,
    /// Enable the LLM context pack (requires PREFLIGHT_LLM_API_KEY and a model).
    #[arg(long, conflicts_with = "no_llm")]
    pub llm: bool,
    /// Disable the LLM context pack even if enabled in configuration.
    #[arg(long)]
    pub no_llm: bool,
    #[arg(long)]
    pub pr_number: Option<u64>,
    #[arg(long)]
    pub pr_title: Option<String>,
    #[arg(long)]
    pub pr_body: Option<String>,
    #[arg(long)]
    pub pr_author: Option<String>,
    /// GitHub owner, required with --post-comment or --apply-labels.
    #[arg(long)]
    pub github_owner: Option<String>,
    /// GitHub repository, required with --post-comment or --apply-labels.
    #[arg(long)]
    pub github_repo: Option<String>,
    /// Create or update the single summary comment on the PR.
    #[arg(long)]
    pub post_comment: bool,
    /// Apply preflight:* labels derived from the findings.
    #[arg(long)]
    pub apply_labels: bool,
    /// comment writes the summary comment and labels; shadow only reports.
    /// Overrides the mode setting in configuration.
    #[arg(long, value_enum)]
    pub mode: Option<ModeArg>,
    /// Replay the LLM context pack from a recorded response file instead of
    /// calling a provider (no API key or network needed). Implies --llm.
    #[arg(long, conflicts_with = "no_llm")]
    pub llm_recorded: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct EvalArgs {
    /// Fixture JSON file or directory of fixture JSON files.
    pub path: PathBuf,
    #[arg(long, value_enum, default_value_t = Format::Markdown)]
    pub format: Format,
    /// Replay each fixture's canned context pack through validation.
    #[arg(long)]
    pub mock_llm: bool,
    /// Only validate the fixture set (schema and annotations), without
    /// running the rules. Exits non-zero if any fixture is invalid.
    #[arg(long)]
    pub check: bool,
    #[arg(long)]
    pub config: Option<PathBuf>,
}

pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Analyze(args) => analyze(&args),
        Command::Config { command } => match command {
            ConfigCommand::Check { repo, config } => {
                let path = config.unwrap_or_else(|| repo.join(".pr-preflight.yml"));
                if path.exists() {
                    Config::load_strict(&path)?;
                    println!("{} is valid", path.display());
                } else {
                    println!(
                        "No configuration at {}; defaults will be used",
                        path.display()
                    );
                }
                Ok(())
            }
        },
        Command::Eval(args) => {
            if args.check {
                let report = eval::check_fixtures(&args.path)?;
                print!("{}", eval::render_check_report(&report));
                if !report.is_valid() {
                    return Err(anyhow!(
                        "{} error(s) in fixture set {}",
                        report.error_count(),
                        args.path.display()
                    ));
                }
                return Ok(());
            }
            let config = match &args.config {
                Some(path) => Config::load_strict(path)?,
                None => Config::default(),
            };
            let summary = eval::run(&args.path, &config, args.mock_llm)?;
            match args.format {
                Format::Markdown => print!("{}", eval::to_markdown(&summary)),
                Format::Json => println!("{}", serde_json::to_string_pretty(&summary)?),
            }
            Ok(())
        }
    }
}

fn github_client(args: &AnalyzeArgs) -> Result<Option<GitHubClient>> {
    if !args.post_comment && !args.apply_labels {
        return Ok(None);
    }
    let owner = args
        .github_owner
        .clone()
        .ok_or_else(|| anyhow!("--github-owner is required to write to GitHub"))?;
    let repo = args
        .github_repo
        .clone()
        .ok_or_else(|| anyhow!("--github-repo is required to write to GitHub"))?;
    if args.pr_number.is_none() {
        return Err(anyhow!("--pr-number is required to write to GitHub"));
    }
    let token = std::env::var("GITHUB_TOKEN").map_err(|_| anyhow!("GITHUB_TOKEN is not set"))?;
    Ok(Some(GitHubClient::new(owner, repo, token)?))
}

fn analyze(args: &AnalyzeArgs) -> Result<()> {
    let loaded = Config::load(&args.repo, args.config.as_deref())?;
    let mut config = loaded.config;
    if args.llm {
        config.llm.enabled = true;
    }
    if args.no_llm {
        config.llm.enabled = false;
    }
    let mode = resolve_mode(config.mode, args.mode);
    let recorded = args.llm_recorded.clone().or_else(|| {
        std::env::var("PREFLIGHT_LLM_RECORDED_FILE")
            .ok()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    });
    if recorded.is_some() {
        config.llm.enabled = true;
    }
    let llm_provider = if !config.llm.enabled {
        LlmProviderKind::None
    } else if recorded.is_some() {
        LlmProviderKind::Recorded
    } else {
        LlmProviderKind::Http
    };

    // Shadow mode never builds a GitHub client: no writes, no reads, and no
    // token or coordinates required. The report is produced in full.
    let writes = planned_github_writes(
        mode,
        args.post_comment,
        args.apply_labels,
        config.labels.enabled,
    );
    if mode == Mode::Shadow {
        eprintln!(
            "pr-preflight: shadow mode: report only, GitHub writes skipped \
             (no summary comment, no labels)"
        );
    }
    let github = if writes.is_empty() {
        None
    } else {
        github_client(args)?
    };
    if let (Some(client), Some(pr_number)) = (&github, args.pr_number) {
        let labels = client.pr_labels(pr_number)?;
        if labels.iter().any(|label| label == "preflight:skip") {
            eprintln!("pr-preflight: skipped by preflight:skip label");
            return Ok(());
        }
    }

    let (base_sha, files) = git::changed_files(&args.repo, &args.base, &args.head, &config)?;
    let patches = git::patches(&args.repo, &base_sha, &args.head, &files);
    let input = AnalysisInput {
        pr: PrMetadata {
            number: args.pr_number,
            title: args.pr_title.clone(),
            body: args.pr_body.clone(),
            author: args.pr_author.clone(),
            base: Some(args.base.clone()),
            head: Some(args.head.clone()),
        },
        files,
        patches,
    };
    let findings = rules::run(&input, &config);

    // Suggested reviewers from CODEOWNERS (spec 001): read-only, and a
    // broken/unreadable file degrades to a warning, never a failed run.
    let mut warnings = loaded.warnings;
    let suggested_reviewers = if config.reviewers.enabled {
        match reviewers::Codeowners::load(&args.repo) {
            Ok(Some(codeowners)) => reviewers::suggest(
                &codeowners,
                &input.files,
                config.reviewers.max,
                &config.reviewers.exclude,
                input.pr.author.as_deref(),
            ),
            Ok(None) => Vec::new(),
            Err(err) => {
                warnings.push(format!("Could not read CODEOWNERS: {err:#}"));
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };

    let (context_pack, llm_status) = if config.llm.enabled {
        match llm_context_pack(&input, &findings, &config, recorded.as_deref()) {
            Ok(pack) => (Some(pack), "context pack generated".to_string()),
            Err(err) => (
                None,
                format!("unavailable, deterministic report only ({err})"),
            ),
        }
    } else {
        (None, "disabled".to_string())
    };

    let report = Report {
        schema_version: 1,
        generated_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
        diff_fingerprint: git::fingerprint(&input.files, &input.patches),
        pr: input.pr.clone(),
        stats: DiffStats::from_files(&input.files),
        files: input.files.clone(),
        findings,
        suggested_reviewers,
        context_pack,
        llm_status,
        run: RunMetadata { mode, llm_provider },
        warnings,
    };

    let markdown = report::to_markdown(&report);
    let json = report::to_json(&report)?;
    if let Some(path) = &args.json_output {
        std::fs::write(path, &json).with_context(|| format!("writing {}", path.display()))?;
    }
    let rendered = match args.format {
        Format::Markdown => markdown.clone(),
        Format::Json => json,
    };
    match &args.output {
        Some(path) => std::fs::write(path, &rendered)
            .with_context(|| format!("writing {}", path.display()))?,
        None => println!("{rendered}"),
    }

    if let (Some(client), Some(pr_number)) = (&github, args.pr_number) {
        for write in &writes {
            match write {
                GitHubWrite::SummaryComment => {
                    client.upsert_summary_comment(pr_number, &markdown)?;
                }
                GitHubWrite::Labels => {
                    client.add_labels(pr_number, &report::labels_for(&report))?;
                }
            }
        }
    }
    Ok(())
}

fn llm_context_pack(
    input: &AnalysisInput,
    findings: &[crate::model::Finding],
    config: &Config,
    recorded: Option<&std::path::Path>,
) -> Result<crate::model::ContextPack> {
    if let Some(path) = recorded {
        let client = RecordedLlmClient::from_file(path)?;
        let (pack, _validation) = generate_context_pack(&client, input, findings, config)?;
        return Ok(pack);
    }
    let api_key = std::env::var("PREFLIGHT_LLM_API_KEY")
        .map_err(|_| anyhow!("PREFLIGHT_LLM_API_KEY is not set"))?;
    let model = config
        .llm
        .model
        .clone()
        .or_else(|| std::env::var("PREFLIGHT_LLM_MODEL").ok())
        .ok_or_else(|| anyhow!("no LLM model configured (llm.model or PREFLIGHT_LLM_MODEL)"))?;
    let base_url = config
        .llm
        .base_url
        .clone()
        .or_else(|| std::env::var("PREFLIGHT_LLM_BASE_URL").ok())
        .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
    let client = HttpLlmClient::new(base_url, api_key, model)?;
    let (pack, _validation) = generate_context_pack(&client, input, findings, config)?;
    Ok(pack)
}
