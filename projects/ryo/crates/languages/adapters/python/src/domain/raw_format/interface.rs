//! The `raw_format` concept's interface.
use super::types::RawSegment;
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use ryo_language::{
    Dictionary, FileColumns, Position, RawFormatFieldRow, Rows, SyntaxCompleteness, TokenText,
};

/// Write a complete raw field request.
pub(crate) trait RawFormatServicePort {
    /// Resolve the decoded spelling of a parser token.
    fn decoded<'f>(&self, columns: &'f FileColumns, at: Position) -> TokenText<'f>;
    /// Node coordinates shared with the traversing reader.
    type Nodes: NodeServicePort;

    /// Whether every token of one literal produced a grammar answer.
    fn segments_whole(&self, parses: &[Option<FormatParseResult>]) -> SyntaxCompleteness;

    /// Combine parser and lexer completeness for the source.
    fn source_whole(&self, completeness: Wholeness) -> SyntaxCompleteness;

    /// Missing segments mark a literal whose grammar answers were incomplete.
    /// Group fields by literal and preserve segment order and ordinal.
    fn field_rows(
        &self,
        segments: impl Iterator<Item = Option<RawSegment>>,
        syntax: &SyntaxFile<'_>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<RawFormatFieldRow>,
    );
}
