use crate::config::Config;
use crate::model::{ChangedFile, FileStatus};
use anyhow::{anyhow, Context, Result};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

const MAX_PATCH_FILES: usize = 300;
const MAX_PATCH_CHARS_PER_FILE: usize = 40_000;

fn git(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .with_context(|| format!("running git {}", args.join(" ")))?;
    if !output.status.success() {
        return Err(anyhow!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

pub fn merge_base(repo: &Path, base: &str, head: &str) -> Result<String> {
    let out = git(repo, &["merge-base", base, head])?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

#[derive(Debug, Default)]
struct Numstat {
    additions: u32,
    deletions: u32,
    is_binary: bool,
}

fn parse_numstat(bytes: &[u8]) -> BTreeMap<String, Numstat> {
    let mut map = BTreeMap::new();
    let mut parts = bytes.split(|b| *b == 0).peekable();
    while let Some(part) = parts.next() {
        if part.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(part);
        let mut fields = text.splitn(3, '\t');
        let additions = fields.next().unwrap_or("-");
        let deletions = fields.next().unwrap_or("-");
        let path = fields.next().unwrap_or("");
        let entry = Numstat {
            additions: additions.parse().unwrap_or(0),
            deletions: deletions.parse().unwrap_or(0),
            is_binary: additions == "-" || deletions == "-",
        };
        if path.is_empty() {
            // Rename/copy in -z mode: "<add>\t<del>\t\0<old>\0<new>\0"
            let _old = parts.next();
            if let Some(new) = parts.next() {
                map.insert(String::from_utf8_lossy(new).into_owned(), entry);
            }
        } else {
            map.insert(path.to_string(), entry);
        }
    }
    map
}

fn parse_name_status(bytes: &[u8]) -> Vec<(FileStatus, Option<String>, String)> {
    let mut out = Vec::new();
    let mut parts = bytes.split(|b| *b == 0).peekable();
    while let Some(part) = parts.next() {
        if part.is_empty() {
            continue;
        }
        let code = String::from_utf8_lossy(part).into_owned();
        let status = match code.chars().next().unwrap_or('?') {
            'A' => FileStatus::Added,
            'M' => FileStatus::Modified,
            'D' => FileStatus::Deleted,
            'R' => FileStatus::Renamed,
            'C' => FileStatus::Copied,
            _ => FileStatus::Unknown,
        };
        if matches!(status, FileStatus::Renamed | FileStatus::Copied) {
            let old = parts
                .next()
                .map(|p| String::from_utf8_lossy(p).into_owned());
            if let Some(new) = parts.next() {
                out.push((status, old, String::from_utf8_lossy(new).into_owned()));
            }
        } else if let Some(path) = parts.next() {
            out.push((status, None, String::from_utf8_lossy(path).into_owned()));
        }
    }
    out
}

pub fn changed_files(
    repo: &Path,
    base: &str,
    head: &str,
    config: &Config,
) -> Result<(String, Vec<ChangedFile>)> {
    let base_sha = merge_base(repo, base, head)?;
    let range = format!("{base_sha}..{head}");
    let numstat = parse_numstat(&git(
        repo,
        &["diff", "--numstat", "-z", "--find-renames", &range],
    )?);
    let statuses = parse_name_status(&git(
        repo,
        &["diff", "--name-status", "-z", "--find-renames", &range],
    )?);

    let mut files: Vec<ChangedFile> = statuses
        .into_iter()
        .map(|(status, old_path, path)| {
            let stats = numstat.get(&path);
            ChangedFile {
                area: config.classify(&path),
                additions: stats.map(|s| s.additions).unwrap_or(0),
                deletions: stats.map(|s| s.deletions).unwrap_or(0),
                is_binary: stats.map(|s| s.is_binary).unwrap_or(false),
                path,
                old_path,
                status,
            }
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((base_sha, files))
}

pub fn patches(
    repo: &Path,
    base_sha: &str,
    head: &str,
    files: &[ChangedFile],
) -> BTreeMap<String, String> {
    let range = format!("{base_sha}..{head}");
    let mut out = BTreeMap::new();
    for file in files.iter().take(MAX_PATCH_FILES) {
        if file.is_binary {
            continue;
        }
        let mut args: Vec<&str> = vec![
            "diff",
            "--unified=3",
            "--no-color",
            "--find-renames",
            &range,
            "--",
            &file.path,
        ];
        if let Some(old) = &file.old_path {
            args.push(old);
        }
        if let Ok(bytes) = git(repo, &args) {
            let mut text = String::from_utf8_lossy(&bytes).into_owned();
            if text.chars().count() > MAX_PATCH_CHARS_PER_FILE {
                text = text.chars().take(MAX_PATCH_CHARS_PER_FILE).collect();
                text.push_str("\n[pr-preflight: patch truncated]\n");
            }
            if !text.is_empty() {
                out.insert(file.path.clone(), text);
            }
        }
    }
    out
}

pub fn fingerprint(files: &[ChangedFile], patches: &BTreeMap<String, String>) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for file in files {
        hasher.update(file.path.as_bytes());
        hasher.update(file.additions.to_le_bytes());
        hasher.update(file.deletions.to_le_bytes());
        if let Some(patch) = patches.get(&file.path) {
            hasher.update(patch.as_bytes());
        }
    }
    format!("{:x}", hasher.finalize())
}
