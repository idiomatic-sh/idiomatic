//! Operations for patterns during witness preparation.
use super::types::{CompiledPattern, PatternKey};
/// Caller-selected pattern compiler for one screening scope.
pub(crate) trait PatternsServicePort: Send + Sync {
    /// Looks up or initializes the compiled matcher for `key`, releasing the memo lock before compiling.
    #[must_use = "Use the compiled pattern to evaluate witnesses or invalidate certificates."]
    fn compile(&self, key: &PatternKey) -> CompiledPattern;
}
