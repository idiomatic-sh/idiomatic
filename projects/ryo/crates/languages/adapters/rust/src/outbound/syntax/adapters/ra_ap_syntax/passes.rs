//! Source and argument passes share one live projection.
use crate::domain::syntax::types::ParserScratch;
use crate::domain::syntax::types::{LexemeText, OpaqueMacros};
use ryo_language::connection::types::FieldRequest;

pub(super) mod arguments;
pub(super) mod decorations;

/// Captured attribute spelling for a requested decoration.
pub(super) struct DecorationReader<'a>(pub(super) &'a AttributeText);
/// Text of the attribute to parse.
type AttributeText = str;
pub(super) mod writer;

/// Visit-local parser borrows and pending macro roots in discovery order.
pub(super) struct RustPassesReader<'a, I, Tree, D> {
    /// Worker recorder.
    pub(super) instruments: &'a I,
    /// Writer supplied by the caller.
    pub(super) writer: &'a mut Tree,
    /// Numeric formatting policy.
    pub(super) decoded: &'a D,
    /// Macros whose arguments are data.
    pub(super) opaque: OpaqueMacros<'static>,
    /// Reusable traversal buffers.
    pub(super) scratch: &'a mut ParserScratch,
    /// Whether to retain grammar separators.
    pub(super) fields: FieldRequest,
}

impl<'a, I, T, D>
    From<(
        &'a I,
        &'a mut T,
        &'a D,
        OpaqueMacros<'static>,
        &'a mut ParserScratch,
        FieldRequest,
    )> for RustPassesReader<'a, I, T, D>
{
    fn from(
        (instruments, writer, decoded, opaque, scratch, fields): (
            &'a I,
            &'a mut T,
            &'a D,
            OpaqueMacros<'static>,
            &'a mut ParserScratch,
            FieldRequest,
        ),
    ) -> Self {
        Self {
            instruments,
            writer,
            decoded,
            opaque,
            scratch,
            fields,
        }
    }
}

impl<'a> From<LexemeText<'a>> for DecorationReader<'a> {
    fn from(text: LexemeText<'a>) -> Self {
        Self(text.0)
    }
}
