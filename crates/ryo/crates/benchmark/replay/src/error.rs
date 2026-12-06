//! Failures reported by capture validation and replay.
/// Invalid capture, collector configuration or replay result.
#[derive(Debug)]
pub struct ReplayError(String);

impl ReplayError {
    /// Describe the failed expectation or operation.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl From<std::io::Error> for ReplayError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ReplayError {}
