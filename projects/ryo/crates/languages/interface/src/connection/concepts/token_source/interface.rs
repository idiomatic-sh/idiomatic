//! Per-file token projection from a selected language.

use crate::author::concepts::symbol_table::types::Symbols;
use ryo_tree::FileTree;

/// Token projection chosen alongside a walk's file source.
pub(crate) trait TokenSource<I: instrumentation::Instruments> {
    /// Collect one word slot per element using the selected token policy.
    fn collect(
        &self,
        tree: &FileTree<I>,
        source: crate::author::types::ByteSlice<'_>,
        symbols: &mut Symbols,
        words: &mut Vec<ryo_relations::Symbol>,
    );
}
