//! The `literal_facts` concept's interface.

use super::types::{LiteralPiece, StringValue};
use crate::domain::literal_facts::types::Properties;
use crate::domain::model::types::TextBuffer;
use crate::domain::node::types::SyntaxFile;
use ruff_python_ast::AnyNodeRef;
use ryo_language::{Flag, Position};

/// The `literal_facts` concept interface.
pub(crate) trait LiteralFacts {
    /// A writer borrowing the selected kit for one worker request.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteLiteralFacts;
    /// Bind a file writer while keeping individual literal reads stateless.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// The kind of a primitive literal and whether it is zero, empty or true, from the parser's payload; none for any other node.
    #[must_use = "caller emits literal properties or resolves literal types from this value"]
    fn properties(&self, node: AnyNodeRef<'_>) -> Option<Properties>;

    /// What the string, f-string or t-string `node` holds: its decoded parts joined (through `buffer` when it has more than one), or
    /// that it interpolates. None for any other node.
    fn string_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> Option<StringValue<'b>>;

    /// What the format spec of an interpolation holds: its literal text, or that it interpolates. None for any other node.
    fn format_spec_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> Option<StringValue<'b>>;

    /// The string tokens of the string `node` into `tokens`, in the order they are written: one for each part of an implicit
    /// concatenation. Nothing for a node that is no string.
    fn string_tokens(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<Position>,
    );

    /// Whether the string at `id` names a module a call loads: the first argument of `__import__(..)` or of
    /// `importlib.import_module(..)`, the callee as it is written.
    #[must_use = "returns a value that should be used by the caller"]
    fn specifier(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> Flag;

    /// The value of a bytes literal as lowercase hexadecimal octets, written into `hex`; nothing for any other node.
    fn bytes_hex(&self, node: AnyNodeRef<'_>, hex: &mut TextBuffer) -> Option<()>;

    /// The literal pieces of the f-string `node`, in the order they are written: its plain string parts and the literal text between
    /// the interpolations of its f-string parts (a format spec's pieces are its interpolation's, not the string's).
    fn fragments<'n>(&self, node: AnyNodeRef<'n>, on_piece: impl FnMut(LiteralPiece<'n>));
}

/// Stream one literal relation in syntax order for a requested file.
pub(crate) trait WriteLiteralFacts {
    /// Write all bytes literal rows for this syntax tree.
    fn bytes_literal_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        owned: &[Position],
        hex: &mut TextBuffer,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::BytesLiteralRow>,
    );
    /// Write all string literal rows for this syntax tree.
    fn string_literal_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        owned: &[Position],
        joined: &mut TextBuffer,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    );
    /// Write all interpolated string literal rows for this syntax tree.
    fn interpolated_string_literal_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::InterpolatedStringLiteralRow>,
    );
    /// Write all literal properties rows for this syntax tree.
    fn literal_properties_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        memo: &mut crate::domain::model_names::types::FixedWords,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralPropertiesRow>,
    );
}
