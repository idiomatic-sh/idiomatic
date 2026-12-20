//! The `literal_facts` concept's interface.
use super::types::{
    BytesHexOutcome, LiteralPiece, LiteralPropertiesMatch, RawFormatBodyMatch, StringValueMatch,
};
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use crate::domain::node::types::TokenPositions;
use crate::domain::raw_format::types::RawFormatToken;
use ruff_python_ast::AnyNodeRef;
use ryo_language::BytesLiteralRow;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::InterpolatedStringLiteralRow;
use ryo_language::LiteralPropertiesRow;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;
use ryo_language::StringLiteralRow;

/// The `literal_facts` concept interface.
pub(crate) trait LiteralFactsServicePort {
    /// The kind of a primitive literal and whether it is zero, empty or true, from the parser's payload; not a primitive literal for any other node.
    #[must_use = "caller emits literal properties or resolves literal types from this value"]
    fn properties(&self, node: AnyNodeRef<'_>) -> LiteralPropertiesMatch;

    /// What the string, f-string or t-string `node` holds: its decoded parts joined (through `buffer` when it has more than one), or
    /// that it interpolates. Not a string for any other node.
    fn string_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> StringValueMatch<'b>;

    /// What the format spec of an interpolation holds: its literal text, or that it interpolates. Not a string for any other node.
    fn format_spec_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> StringValueMatch<'b>;

    /// The value of a bytes literal as lowercase hexadecimal octets, written into `hex`; not a bytes literal for any other node.
    fn bytes_hex(&self, node: AnyNodeRef<'_>, hex: &mut TextBuffer) -> BytesHexOutcome;
    /// Observer shared with each projection.
    type Recorder: Instruments;
    /// Borrow the selected observer.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind one destination before producing any rows.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)> + LiteralProjectionServicePort<Out>
    where
        Self: 'a,
        Out: 'a;

    /// Borrow an ordinary string's original body without its prefix and delimiters.
    fn raw_body<'a>(&self, token: RawFormatToken<'a>) -> RawFormatBodyMatch<'a>;

    /// The literal pieces of the f-string `node`, in the order they are written: its plain string parts and the literal text between
    /// the interpolations of its f-string parts (a format spec's pieces are its interpolation's, not the string's).
    fn fragments<'n>(&self, node: AnyNodeRef<'n>) -> impl Iterator<Item = LiteralPiece<'n>>;

    /// The string tokens of the string `node` into `tokens`, in the order they are written: one for each part of an implicit
    /// concatenation. Nothing for a node that is no string.
    fn string_tokens(
        &self,
        file: &SyntaxFile<'_>,
        node: AnyNodeRef<'_>,
        tokens: &mut TokenPositions,
    );

    /// Whether the string at `id` names a module a call loads: the first argument of `__import__(..)` or of
    /// `importlib.import_module(..)`, the callee as it is written.
    #[must_use = "returns a value that should be used by the caller"]
    fn specifier(&self, file: &SyntaxFile<'_>, id: Position) -> Flag;
}
/// Write directly to one bound relation destination.
pub(crate) trait LiteralProjectionServicePort<Out> {
    /// Write all bytes literal rows for this syntax tree.
    fn bytes_literal_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        owned: &[Position],
        hex: &mut TextBuffer,
        words: &mut Dictionary,
    ) where
        Out: Rows<BytesLiteralRow>;
    /// Write all string literal rows for this syntax tree.
    fn string_literal_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        owned: &[Position],
        joined: &mut TextBuffer,
        words: &mut Dictionary,
    ) where
        Out: Rows<StringLiteralRow>;
    /// Write all interpolated string literal rows for this syntax tree.
    fn interpolated_string_literal_rows(&mut self, syntax: &SyntaxFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<InterpolatedStringLiteralRow>;
    /// Write all literal properties rows for this syntax tree.
    fn literal_properties_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        memo: &mut FixedWords,
        words: &mut Dictionary,
    ) where
        Out: Rows<LiteralPropertiesRow>;
}
