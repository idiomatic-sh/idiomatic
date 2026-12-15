//! The `raw_format` concept's interface.

use super::types::RawSegment;
use crate::domain::format_syntax::types::FormatParseResult;
use ryo_language::SyntaxCompleteness;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows};

/// Write a complete raw field request.
pub(crate) trait RawFormatServicePort {
    /// Resolve the decoded spelling of a parser token.
    fn decoded<'f>(
        &self,
        columns: &'f ryo_language::FileColumns,
        at: ryo_language::Position,
    ) -> ryo_language::TokenText<'f>;
    /// Node coordinates shared with the traversing reader.
    type Nodes: crate::domain::node::interface::NodeServicePort;

    /// Whether every token of one literal produced a grammar answer.
    fn segments_whole(&self, parses: &[Option<FormatParseResult>]) -> SyntaxCompleteness;

    /// Combine parser and lexer completeness for the source.
    fn source_whole(
        &self,
        completeness: crate::domain::node::types::Wholeness,
    ) -> SyntaxCompleteness;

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
