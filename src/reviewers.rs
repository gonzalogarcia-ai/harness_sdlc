//! Suggested reviewers from `CODEOWNERS` (spec 001).
//!
//! Deterministic and read-only: this module only *suggests* reviewers in
//! the report. It never requests a review or writes to GitHub.

use crate::model::{ChangedFile, SuggestedReviewer};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    pattern: String,
    owners: Vec<String>,
}

/// Parsed `CODEOWNERS` rules, in file order. For each path the last
/// matching rule wins, mirroring GitHub.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Codeowners {
    rules: Vec<Rule>,
}

impl Codeowners {
    pub fn parse(text: &str) -> Self {
        let mut rules = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut tokens = line.split_whitespace();
            let Some(pattern) = tokens.next() else {
                continue;
            };
            let mut owners: Vec<String> = Vec::new();
            for token in tokens {
                if token.starts_with('#') {
                    break;
                }
                if is_valid_owner(token)
                    && !owners
                        .iter()
                        .any(|owner| normalize(owner) == normalize(token))
                {
                    owners.push(token.to_string());
                }
            }
            // A pattern with no (valid) owners is kept on purpose: on
            // GitHub it clears ownership assigned by earlier patterns.
            rules.push(Rule {
                pattern: pattern.to_string(),
                owners,
            });
        }
        Self { rules }
    }

    /// GitHub lookup order: repository root, then `.github/`, then `docs/`.
    pub fn locate(repo: &Path) -> Option<PathBuf> {
        ["CODEOWNERS", ".github/CODEOWNERS", "docs/CODEOWNERS"]
            .iter()
            .map(|relative| repo.join(relative))
            .find(|candidate| candidate.is_file())
    }

    pub fn load(repo: &Path) -> Result<Option<Self>> {
        match Self::locate(repo) {
            None => Ok(None),
            Some(path) => {
                let text = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading {}", path.display()))?;
                Ok(Some(Self::parse(&text)))
            }
        }
    }

    pub fn owners_for(&self, path: &str) -> &[String] {
        self.rules
            .iter()
            .rev()
            .find(|rule| pattern_matches(&rule.pattern, path))
            .map(|rule| rule.owners.as_slice())
            .unwrap_or(&[])
    }
}

/// Aggregate owners across the changed files, ranked by covered files
/// (descending), then owner name. `exclude` entries and the PR `author`
/// are never suggested; comparison ignores a leading `@` and case.
pub fn suggest(
    codeowners: &Codeowners,
    files: &[ChangedFile],
    max: usize,
    exclude: &[String],
    author: Option<&str>,
) -> Vec<SuggestedReviewer> {
    if max == 0 {
        return Vec::new();
    }
    let excluded: Vec<String> = exclude.iter().map(|owner| normalize(owner)).collect();
    let author = author.map(normalize);
    let mut by_owner: BTreeMap<String, SuggestedReviewer> = BTreeMap::new();
    for file in files {
        for owner in codeowners.owners_for(&file.path) {
            let key = normalize(owner);
            if excluded.contains(&key) || author.as_deref() == Some(key.as_str()) {
                continue;
            }
            let entry = by_owner.entry(key).or_insert_with(|| SuggestedReviewer {
                owner: owner.clone(),
                files: Vec::new(),
            });
            if !entry.files.contains(&file.path) {
                entry.files.push(file.path.clone());
            }
        }
    }
    let mut suggestions: Vec<SuggestedReviewer> = by_owner.into_values().collect();
    for suggestion in &mut suggestions {
        suggestion.files.sort();
    }
    suggestions.sort_by(|a, b| {
        b.files
            .len()
            .cmp(&a.files.len())
            .then_with(|| normalize(&a.owner).cmp(&normalize(&b.owner)))
            .then_with(|| a.owner.cmp(&b.owner))
    });
    suggestions.truncate(max);
    suggestions
}

/// `@user`, `@org/team`, or an email address.
pub fn is_valid_owner(token: &str) -> bool {
    if let Some(name) = token.strip_prefix('@') {
        let parts: Vec<&str> = name.split('/').collect();
        return (parts.len() == 1 || parts.len() == 2)
            && parts.iter().all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            });
    }
    match token.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && token
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '-' | '_' | '+'))
        }
        None => false,
    }
}

fn normalize(owner: &str) -> String {
    owner.trim().trim_start_matches('@').to_ascii_lowercase()
}

/// CODEOWNERS/gitignore-style pattern matching. See
/// `specs/001-reviewer-routing/plan.md` for the exact semantics.
fn pattern_matches(pattern: &str, path: &str) -> bool {
    let path = path.trim_start_matches('/');
    if path.is_empty() {
        return false;
    }
    let path_segments: Vec<&str> = path.split('/').collect();

    let directory_only = pattern.len() > 1 && pattern.ends_with('/');
    let pattern = pattern.trim_end_matches('/');
    if pattern.is_empty() {
        return false;
    }
    let anchored = pattern.starts_with('/') || pattern.contains('/');
    let pattern = pattern.trim_start_matches('/');

    if !anchored {
        // No slash: matches a segment at any depth — the basename, or a
        // directory segment (which then covers everything under it).
        return path_segments.iter().enumerate().any(|(index, segment)| {
            segment_matches(pattern, segment)
                && (!directory_only || index + 1 < path_segments.len())
        });
    }

    let pattern_segments: Vec<&str> = pattern.split('/').collect();
    if directory_only {
        // Pattern must match a leading directory of the path.
        return (1..path_segments.len())
            .any(|end| segments_match(&pattern_segments, &path_segments[..end]));
    }
    if segments_match(&pattern_segments, &path_segments) {
        return true;
    }
    // A literal pattern naming a directory covers everything under it
    // (`/build` owns `build/out/app.js`). Wildcard patterns must match
    // the whole path, so `docs/*` does not swallow nested files.
    !pattern.contains(['*', '?'])
        && path_segments.len() > pattern_segments.len()
        && segments_match(&pattern_segments, &path_segments[..pattern_segments.len()])
}

fn segments_match(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| segments_match(rest, &path[skip..])),
        Some((head, rest)) => match path.split_first() {
            Some((segment, tail)) => segment_matches(head, segment) && segments_match(rest, tail),
            None => false,
        },
    }
}

/// `*` and `?` within a single path segment.
fn segment_matches(pattern: &str, segment: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let segment: Vec<char> = segment.chars().collect();
    // Classic wildcard DP; segments are short.
    let mut dp = vec![vec![false; segment.len() + 1]; pattern.len() + 1];
    dp[0][0] = true;
    for i in 1..=pattern.len() {
        if pattern[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
    }
    for i in 1..=pattern.len() {
        for j in 1..=segment.len() {
            dp[i][j] = match pattern[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                c => c == segment[j - 1] && dp[i - 1][j - 1],
            };
        }
    }
    dp[pattern.len()][segment.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn changed(path: &str) -> ChangedFile {
        ChangedFile {
            path: path.to_string(),
            old_path: None,
            status: Default::default(),
            additions: 1,
            deletions: 0,
            is_binary: false,
            area: Config::default().classify(path),
        }
    }

    #[test]
    fn parsing_ignores_comments_blanks_and_invalid_owners() {
        let codeowners = Codeowners::parse(
            "# comment\n\n*.md @docs-team not-an-owner @org/writers docs@example.com\nsrc/ @alice # trailing\n",
        );
        assert_eq!(
            codeowners.owners_for("README.md"),
            ["@docs-team", "@org/writers", "docs@example.com"]
        );
        assert_eq!(codeowners.owners_for("src/main.rs"), ["@alice"]);
    }

    #[test]
    fn last_matching_pattern_wins_and_ownerless_clears() {
        let codeowners = Codeowners::parse("* @everyone\n*.rs @rustaceans\nsrc/generated/\n");
        assert_eq!(codeowners.owners_for("src/main.rs"), ["@rustaceans"]);
        assert_eq!(codeowners.owners_for("notes.txt"), ["@everyone"]);
        assert!(codeowners.owners_for("src/generated/api.rs").is_empty());
    }

    #[test]
    fn anchored_patterns_match_from_root_only() {
        assert!(pattern_matches("/docs/guide.md", "docs/guide.md"));
        assert!(!pattern_matches("/docs/guide.md", "web/docs/guide.md"));
        assert!(pattern_matches("docs/guide.md", "docs/guide.md"));
        assert!(!pattern_matches("docs/guide.md", "web/docs/guide.md"));
    }

    #[test]
    fn slashless_patterns_match_basename_at_any_depth() {
        assert!(pattern_matches("*.md", "README.md"));
        assert!(pattern_matches("*.md", "docs/deep/guide.md"));
        assert!(!pattern_matches("*.md", "docs/guide.txt"));
        assert!(pattern_matches("Makefile", "tools/build/Makefile"));
    }

    #[test]
    fn star_stays_in_segment_double_star_crosses() {
        assert!(pattern_matches("docs/*", "docs/guide.md"));
        assert!(!pattern_matches("docs/*", "docs/nested/guide.md"));
        assert!(pattern_matches("docs/**", "docs/nested/guide.md"));
        assert!(pattern_matches("**/*.tf", "main.tf"));
        assert!(pattern_matches("**/*.tf", "terraform/prod/main.tf"));
        assert!(pattern_matches(
            "src/**/test_*.py",
            "src/a/b/test_orders.py"
        ));
        assert!(pattern_matches("src/**/test_*.py", "src/test_orders.py"));
        assert!(!pattern_matches("src/*.py", "src/nested/orders.py"));
    }

    #[test]
    fn directory_patterns_cover_contents_at_any_depth() {
        assert!(pattern_matches("terraform/", "terraform/prod/main.tf"));
        assert!(pattern_matches("terraform/", "infra/terraform/main.tf"));
        assert!(!pattern_matches("terraform/", "terraform"));
        assert!(pattern_matches("/build/", "build/out/app.js"));
        assert!(!pattern_matches("/build/", "web/build/out/app.js"));
        // Literal directory pattern without trailing slash.
        assert!(pattern_matches("/build", "build/out/app.js"));
        assert!(pattern_matches("vendor", "web/vendor/lib.js"));
    }

    #[test]
    fn suggestions_rank_cap_exclude_and_skip_author() {
        let codeowners =
            Codeowners::parse("* @alice\nsrc/ @bob\nterraform/ @carol\n*.md @alice @dave\n");
        let files = vec![
            changed("src/main.rs"),
            changed("src/lib.rs"),
            changed("terraform/main.tf"),
            changed("README.md"),
            changed("docs/guide.md"),
        ];
        // alice: 2 (both .md), dave: 2, bob: 2, carol: 1.
        let all = suggest(&codeowners, &files, 10, &[], None);
        let owners: Vec<&str> = all.iter().map(|s| s.owner.as_str()).collect();
        assert_eq!(owners, ["@alice", "@bob", "@dave", "@carol"]);
        assert_eq!(all[0].files, ["README.md", "docs/guide.md"]);

        let capped = suggest(&codeowners, &files, 2, &[], None);
        assert_eq!(capped.len(), 2);

        // Exclusion is case- and @-insensitive; author is never suggested.
        let filtered = suggest(&codeowners, &files, 10, &["BOB".to_string()], Some("alice"));
        let owners: Vec<&str> = filtered.iter().map(|s| s.owner.as_str()).collect();
        assert_eq!(owners, ["@dave", "@carol"]);
    }

    #[test]
    fn no_codeowners_match_means_no_suggestions() {
        let codeowners = Codeowners::parse("*.rs @rustaceans\n");
        assert!(suggest(&codeowners, &[changed("README.md")], 3, &[], None).is_empty());
        assert!(suggest(
            &Codeowners::default(),
            &[changed("src/main.rs")],
            3,
            &[],
            None
        )
        .is_empty());
    }

    #[test]
    fn locate_follows_github_precedence() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join(".github")).unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/CODEOWNERS"), "* @docs\n").unwrap();
        assert_eq!(Codeowners::locate(root), Some(root.join("docs/CODEOWNERS")));
        std::fs::write(root.join(".github/CODEOWNERS"), "* @github-dir\n").unwrap();
        assert_eq!(
            Codeowners::locate(root),
            Some(root.join(".github/CODEOWNERS"))
        );
        std::fs::write(root.join("CODEOWNERS"), "* @root\n").unwrap();
        let loaded = Codeowners::load(root).expect("load").expect("present");
        assert_eq!(loaded.owners_for("anything.txt"), ["@root"]);
    }
}
