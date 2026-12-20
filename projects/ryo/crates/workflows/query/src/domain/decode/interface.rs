//! Contract for pure decoding of engine answer tables and tabular `rows` projection.

use super::types::{
    DecodedAnswer, DecodedEmittedRows, EmittedRow, ProjectedRows, QueryColumnHeadings,
    QueryPlurality, RowLimit,
};
use ryo_engine::answers::types::AnswerWords;
use ryo_engine::cross_file::types::CrossFilePartial;
use ryo_engine::scan::types::PartialRead;
use ryo_language::author::types::FilePath;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::lower::schema::RuleId;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;

/// Pure answer decoding and tabular row projection contract.
pub(crate) trait DecodeServicePort: Send + Sync {
    /// Bind one stored answer table for decoding under this decoder's answer-word resolver.
    type Table<'a, T>: From<(&'a Self, &'a T)> + DecodeTableServicePort
    where
        Self: 'a,
        T: StoredReadServicePort + 'a;

    /// Decodes partial-evidence reads from an empty rule answer into [`DecodedAnswer`].
    fn decode_empty_answer(
        &self,
        rule: &RuleId,
        path: &FilePath,
        partial: &[PartialRead],
    ) -> DecodedAnswer;

    /// Decodes a syntax-rejected file outcome into a [`DecodedAnswer`] carrying one skip entry.
    fn decode_syntax_rejected(&self, rule: &RuleId, path: &FilePath) -> DecodedAnswer;

    /// Appends cross-file skipped file paths and attributed partial reads onto `decoded`.
    fn append_cross_file_extras(
        &self,
        rule: &RuleId,
        skipped_paths: &[FilePath],
        partials: &[CrossFilePartial],
        decoded: &mut DecodedAnswer,
    );

    /// Projects decoded [`EmittedRow`]s onto the unioned query headings with [`RowLimit`]
    /// truncation.
    fn project_rows(
        &self,
        query_headings: &[QueryColumnHeadings],
        emitted: &[EmittedRow],
        limit: RowLimit,
        plurality: QueryPlurality,
    ) -> ProjectedRows;
}

/// Decodes a single bound stored answer table.
pub(crate) trait DecodeTableServicePort {
    /// Decodes all rows of the bound answer table using a single read guard on `words`.
    fn decode_answers(
        &self,
        rule: &RuleId,
        emit: &PlanEmit,
        shape: &Shape,
        words: &AnswerWords,
    ) -> DecodedEmittedRows;

    /// Decodes the bound `Rows` answer table and its partial reads into [`DecodedAnswer`].
    fn decode_rows_answer(
        &self,
        rule: &RuleId,
        path: &FilePath,
        emit: &PlanEmit,
        shape: &Shape,
        words: &AnswerWords,
        partial: &[PartialRead],
    ) -> DecodedAnswer;
}
