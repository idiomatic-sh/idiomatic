//! Comment contents without delimiters.
use ryo_language::{Flag, NameText};

/// Source slice and its Rust documentation status.
pub(super) struct CommentBody<'a> {
    /// Original contents, possibly empty.
    pub text: NameText<'a>,
    /// Whether rustdoc interprets the delimiters.
    pub doc: Flag,
}
