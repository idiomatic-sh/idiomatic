//! Worker inputs for the indentation reader.

/// Selected indent region collaborators retained by the worker.
#[derive(Debug)]
pub(super) struct IndentRegionInputs<G, L, C, Voc> {
    /// Worker-selected spelling operations.
    pub(super) spelling: Voc,
    /// Syntax node access selected by the provider.
    pub(super) nodes: G,
    /// File-level indentation scan.
    pub(super) layout: L,
    /// Encode cells with the worker’s table vocabulary.
    pub(super) cells: C,
}
