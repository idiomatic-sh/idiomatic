//! The `raw_format` concept's interface.

use super::types::RawSegments;
use super::types::{RawFormatBody, RawFormatToken};
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node_projection::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows, SyntaxCompleteness};

/// The `raw_format` concept interface.
pub(crate) trait RawFormat: Sized {
    /// Field writer bound once to a file's lending stream.
    type Writer<'a, S: SegmentStream>: WriteRawFields<'a, S, Self>
    where
        Self: 'a;
    /// Recorder shared by the grammar and each bound writer.
    fn instruments(&self) -> &impl ryo_language::Instruments;
    /// Emit a fully parsed literal, keeping ordinals continuous across its tokens.
    fn literal_fields(
        &self,
        segments: RawSegments<'_>,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl Rows<RawFormatFieldRow>,
    );

    /// Percent-format vocabulary shared with the raw field writer.
    fn format(&self) -> &impl crate::domain::format_syntax::interface::FormatSyntax;
    /// Whether every token of a string was parsed.
    fn segments_whole(&self, parses: &[Option<FormatParseResult>]) -> SyntaxCompleteness;
    /// Whether the file was read whole by its parser and lexer.
    fn source_whole(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
    ) -> SyntaxCompleteness;

    /// Check the ordinary string-token envelope and borrow its raw body unchanged.
    fn body<'a>(&self, token: RawFormatToken<'a>) -> Option<RawFormatBody<'a>>;
}

/// A lending iterator over literals with independently parsed token spellings.
pub(crate) trait SegmentStream {
    /// Borrow the next literal and its answers until the next advance.
    fn next_segments(&mut self) -> Option<RawSegments<'_>>;
}

/// Execute one file's raw-field projection over its bound stream.
pub(crate) trait WriteRawFields<'a, S: SegmentStream, P: RawFormat> {
    /// Bind the provider grammar and file-local stream without collecting its answers.
    fn new(policy: &'a P, strings: S) -> Self;
    /// Project the complete file or report a partial read.
    fn field_rows(
        &mut self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl Rows<RawFormatFieldRow>,
    );
}
