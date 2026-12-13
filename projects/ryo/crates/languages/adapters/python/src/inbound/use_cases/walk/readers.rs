//! The readers of the `walk` use case, one concept each.

pub(crate) mod brace_format;
pub(crate) mod format;
pub(crate) mod format_specification;
pub(crate) mod literal_expression;
pub(crate) mod raw_format;
pub(crate) mod source_location;
pub(crate) mod token_link;

use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::relations::types::PythonFile;
use ryo_language::{
    ByteSlice, Bytes, Coverage, Dictionary, FileTree, Instruments, KindBits, Relation, Rows,
    TextCarriage, WalkVocabulary,
};

/// Scope of a format request. Only raw segments support an indexed lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormatBatch {
    /// Read all carriers and write the complete batch.
    Whole,
    /// Inspect the tokens of one literal by its public node key.
    Segment(ryo_language::CellWord),
}

/// Write brace format relations for a walked file.
pub(crate) trait BraceRows {
    /// Writes `brace-format-parse` rows for `file` into `rows`.
    fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::BraceFormatParseRow>,
    );
    /// Writes `brace-format-field` rows for `file` into `rows`.
    fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::BraceFormatFieldRow>,
    );
}

/// Write format relations for a walked file.
pub(crate) trait PercentRows {
    /// Writes `format-parse` rows for `file` into `rows`.
    fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::FormatParseRow>,
    );
    /// Writes `format-field` rows for `file` into `rows`.
    fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::FormatFieldRow>,
    );
}

/// Write literal expression relations for a walked file.
pub(crate) trait LiteralRows {
    /// Writes `literal-expression-parse` rows for `file` into `rows`.
    fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::LiteralExpressionParseRow>,
    );
}

/// Write format specification relations for a walked file.
pub(crate) trait SpecificationRows {
    /// Writes `format-specification` rows for `file` into `rows`.
    fn fill_spec(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::FormatSpecificationRow>,
    );
}

/// Write raw format relations for a walked file.
pub(crate) trait RawRows {
    /// Fills `raw-format-segment`, supporting keyed fills by `RawFormatSegmentColumn::Id`.
    fn fill_segment(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        batch: FormatBatch,
        rows: &mut impl Rows<ryo_language::RawFormatSegmentRow>,
    );
    /// Reuse the file's scratch buffers without staging the parsed file.
    fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::RawFormatFieldRow>,
    );
}

/// Readers sharing string decoding and the native format grammars.
pub(crate) struct FormatReaders<B, F, L, P, Q> {
    /// Standard specification reader.
    pub(crate) format_spec: Q,
    /// Brace-format rows.
    pub(crate) brace_format: std::sync::Arc<B>,
    /// Grammar shared by the raw segment and field readers.
    pub(crate) raw_format: P,
    /// Decoded percent-format rows.
    pub(crate) percent: F,
    /// Literal-expression rows.
    pub(crate) literal_expression: L,
}

/// Write project notes from one lent walk.
pub(crate) trait WriteNotes<I: Instruments> {
    /// Extract imports from the original bytes and serialize the resulting note.
    fn write_source(
        &self,
        syntax: &SyntaxFile<'_, I>,
        tree: &FileTree<I>,
        bytes: ByteSlice<'_>,
        out: &mut Bytes,
    );
}

/// Publish complete trees with the provider vocabulary and coverage declarations.
pub(crate) trait WalkPublication<I: Instruments> {
    /// Close the writer before exposing its tree to row readers.
    fn finish<'w>(&self, writer: &'w mut ryo_language::FileTreeWriter<'_, I>) -> &'w FileTree<I>;
    /// Names in provider code order.
    fn vocabulary(&self) -> WalkVocabulary;
    /// Relations answered by this walk.
    fn coverage(&self, relation: Relation) -> Coverage;
    /// Whether an element carries its original spelling.
    fn spells(&self, kind: KindBits) -> TextCarriage;
}
