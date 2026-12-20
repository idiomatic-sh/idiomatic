//! Inspect a single go.mod syntax tree in source order.
use super::types::FoundModuleMapping;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::literals::types::Unquoted;
use crate::domain::modules::types::RequiredLine;
use ryo_language::Position;
/// Read the manifest rows from a walked file.
pub(crate) trait ModuleLinesServicePort {
    /// Decodes a `go.mod` word token (unquoting if quoted).
    fn word_text<'a>(&self, tree: &WalkedTree<'a>, at: Position) -> Unquoted<'a>;
    /// Read the requirements of both individual lines and require blocks.
    /// Each pull through the first exhaustion is measured. Later pulls do no work.
    fn requirements<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
    ) -> impl Iterator<Item = RequiredLine> + 'a;
    /// Returns the `Mapping` row info for a `go.mod` file or `require` block.
    fn mapping_of(&self, tree: &WalkedTree<'_>, at: Position) -> FoundModuleMapping;
}
