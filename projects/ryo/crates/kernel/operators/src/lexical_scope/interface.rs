//! Local service contract for the arena-backed lexical scope service.

use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort as LanguageLexicalScopeServicePort;
use ryo_relations::table::types::ByteSpan;

/// Profiled arena-backed lexical scope service implementing the language provider scope port.
pub trait LexicalScopeServicePort: LanguageLexicalScopeServicePort {
    /// Open a fresh per-file lexical scope session initialized at `root_span`.
    fn open_session(&self, root_span: ByteSpan) -> Self::Session;
}
