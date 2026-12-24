use crate::report::MARKER;
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
pub struct IssueComment {
    pub id: u64,
    pub body: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Label {
    name: String,
}

#[derive(Debug, Deserialize)]
struct PullRequest {
    labels: Vec<Label>,
}

pub fn find_summary_comment(comments: &[IssueComment]) -> Option<u64> {
    comments
        .iter()
        .find(|comment| {
            comment
                .body
                .as_deref()
                .map(|body| body.contains(MARKER))
                .unwrap_or(false)
        })
        .map(|comment| comment.id)
}

pub struct GitHubClient {
    base_url: String,
    owner: String,
    repo: String,
    token: String,
    client: reqwest::blocking::Client,
}

impl GitHubClient {
    pub fn new(owner: String, repo: String, token: String) -> Result<Self> {
        Self::with_base_url("https://api.github.com".into(), owner, repo, token)
    }

    pub fn with_base_url(
        base_url: String,
        owner: String,
        repo: String,
        token: String,
    ) -> Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("pr-preflight")
            .build()
            .context("building HTTP client")?;
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            owner,
            repo,
            token,
            client,
        })
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::blocking::RequestBuilder {
        self.client
            .request(method, format!("{}{}", self.base_url, path))
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
    }

    fn send_json<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::blocking::RequestBuilder,
        what: &str,
    ) -> Result<T> {
        let response = request.send().with_context(|| what.to_string())?;
        let status = response.status();
        if !status.is_success() {
            return Err(anyhow!("{what} failed with HTTP {status}"));
        }
        response
            .json()
            .with_context(|| format!("parsing response for {what}"))
    }

    pub fn pr_labels(&self, pr_number: u64) -> Result<Vec<String>> {
        let path = format!("/repos/{}/{}/pulls/{}", self.owner, self.repo, pr_number);
        let pr: PullRequest = self.send_json(
            self.request(reqwest::Method::GET, &path),
            "fetching pull request",
        )?;
        Ok(pr.labels.into_iter().map(|label| label.name).collect())
    }

    pub fn list_comments(&self, pr_number: u64) -> Result<Vec<IssueComment>> {
        let mut all = Vec::new();
        for page in 1..=10 {
            let path = format!(
                "/repos/{}/{}/issues/{}/comments?per_page=100&page={}",
                self.owner, self.repo, pr_number, page
            );
            let comments: Vec<IssueComment> = self.send_json(
                self.request(reqwest::Method::GET, &path),
                "listing PR comments",
            )?;
            let count = comments.len();
            all.extend(comments);
            if count < 100 {
                break;
            }
        }
        Ok(all)
    }

    /// Create the summary comment, or update the existing one in place.
    pub fn upsert_summary_comment(&self, pr_number: u64, body: &str) -> Result<u64> {
        let comments = self.list_comments(pr_number)?;
        if let Some(comment_id) = find_summary_comment(&comments) {
            let path = format!(
                "/repos/{}/{}/issues/comments/{}",
                self.owner, self.repo, comment_id
            );
            let updated: IssueComment = self.send_json(
                self.request(reqwest::Method::PATCH, &path)
                    .json(&json!({ "body": body })),
                "updating summary comment",
            )?;
            Ok(updated.id)
        } else {
            let path = format!(
                "/repos/{}/{}/issues/{}/comments",
                self.owner, self.repo, pr_number
            );
            let created: IssueComment = self.send_json(
                self.request(reqwest::Method::POST, &path)
                    .json(&json!({ "body": body })),
                "creating summary comment",
            )?;
            Ok(created.id)
        }
    }

    pub fn add_labels(&self, pr_number: u64, labels: &[String]) -> Result<()> {
        if labels.is_empty() {
            return Ok(());
        }
        let path = format!(
            "/repos/{}/{}/issues/{}/labels",
            self.owner, self.repo, pr_number
        );
        let _: Vec<Label> = self.send_json(
            self.request(reqwest::Method::POST, &path)
                .json(&json!({ "labels": labels })),
            "adding labels",
        )?;
        Ok(())
    }
}
