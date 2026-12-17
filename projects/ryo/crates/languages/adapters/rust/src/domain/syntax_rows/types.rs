//! Comment contents without delimiters.
use ryo_language::Flag;
use ryo_language::NameText;

/// Source slice and its Rust documentation status.
pub(super) struct CommentBody<'a> {
    /// Original contents, possibly empty.
    pub text: NameText<'a>,
    /// Whether rustdoc interprets the delimiters.
    pub doc: Flag,
}

/// The worker’s selected read and encoding ports for syntax rows.
#[derive(Clone, Debug)]
pub(super) struct SyntaxRowsPorts<V, E, C> {
    /// Traverse the file and translate symbols.
    pub(super) view: V,
    /// Read the parsed tree.
    pub(super) elements: E,
    /// Encode identifiers.
    pub(super) cells: C,
}
