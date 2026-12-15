//! Parse a shared module catalog and ordered rule sources.
use crate::parse::types::{ParsedModules, RuleProgram, RuleText, UnreadFragment};
use crate::ryo_ql_syntax::types::QueryModuleCatalog;
/// Admission of the program texts supplied by a caller.
pub trait ParseServicePort: Send + Sync {
    /// Read all modules once; refuse the catalog on its first unreadable fragment.
    ///
    /// # Errors
    ///
    /// Names the first unreadable fragment and preserves its parser diagnostic.
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>;
    /// Read each rule, preserving its position and its own refusal.
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram>;
}
