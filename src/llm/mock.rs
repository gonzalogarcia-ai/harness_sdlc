use super::LlmClient;
use anyhow::Result;
use std::cell::RefCell;

/// Deterministic client for tests and `eval --mock-llm`.
pub struct MockLlmClient {
    responses: RefCell<Vec<String>>,
    pub calls: RefCell<Vec<(String, String)>>,
}

impl MockLlmClient {
    pub fn new(responses: Vec<String>) -> Self {
        Self {
            responses: RefCell::new(responses.into_iter().rev().collect()),
            calls: RefCell::new(Vec::new()),
        }
    }

    pub fn single(response: String) -> Self {
        Self::new(vec![response])
    }
}

impl LlmClient for MockLlmClient {
    fn complete(&self, system: &str, user: &str) -> Result<String> {
        self.calls
            .borrow_mut()
            .push((system.to_string(), user.to_string()));
        Ok(self
            .responses
            .borrow_mut()
            .pop()
            .unwrap_or_else(|| "{}".to_string()))
    }
}
