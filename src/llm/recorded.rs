use super::LlmClient;
use anyhow::{anyhow, Context, Result};
use std::cell::RefCell;
use std::path::Path;

/// Deterministic provider that replays recorded model replies from a local
/// file, so the context-pack path (parsing, citation validation, retry,
/// degradation) can be exercised with no provider, key or network.
///
/// File format: either one raw reply (the exact text a model returned), or
/// a JSON array of replies consumed in order — strings, or objects that are
/// serialized back to text — so a rejected first reply and an accepted
/// retry can both be rehearsed. When the replies run out the last one
/// repeats, which makes a single invalid reply deterministically exercise
/// the retry-then-degrade path.
///
/// Recorded text is untrusted model output: it is only ever parsed and
/// citation-validated by `generate_context_pack`, never executed or echoed.
pub struct RecordedLlmClient {
    responses: RefCell<Vec<String>>,
    pub calls: RefCell<Vec<(String, String)>>,
}

impl RecordedLlmClient {
    pub fn from_file(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading recorded LLM responses {}", path.display()))?;
        Self::from_text(&text)
            .with_context(|| format!("parsing recorded LLM responses {}", path.display()))
    }

    pub fn from_text(text: &str) -> Result<Self> {
        let responses = match serde_json::from_str::<serde_json::Value>(text.trim()) {
            Ok(serde_json::Value::Array(items)) => {
                if items.is_empty() {
                    return Err(anyhow!("recorded response array is empty"));
                }
                items
                    .into_iter()
                    .map(|item| match item {
                        serde_json::Value::String(reply) => reply,
                        other => other.to_string(),
                    })
                    .collect()
            }
            // A single JSON object is one reply; anything else is raw text.
            _ => vec![text.trim().to_string()],
        };
        if responses.iter().any(|reply| reply.trim().is_empty()) {
            return Err(anyhow!("recorded response is empty"));
        }
        Ok(Self {
            responses: RefCell::new(responses.into_iter().rev().collect()),
            calls: RefCell::new(Vec::new()),
        })
    }
}

impl LlmClient for RecordedLlmClient {
    fn complete(&self, system: &str, user: &str) -> Result<String> {
        self.calls
            .borrow_mut()
            .push((system.to_string(), user.to_string()));
        let mut responses = self.responses.borrow_mut();
        // Repeat the last reply instead of inventing one: a single recorded
        // reply must behave the same on the retry as on the first call.
        Ok(if responses.len() > 1 {
            responses.pop().expect("more than one response")
        } else {
            responses.last().expect("at least one response").clone()
        })
    }
}
