//! Pure decoding of engine answers into emitted rows and tabular `rows` projections.
use super::constants::{COLUMN_HEADING, LINE_HEADING, NULL_CELL_WORD, RULE_HEADING};
use super::interface::{DecodeServicePort, DecodeTableServicePort};
use super::types::DecodedEmittedRows;
use super::types::QueryColumnHeadings;
use super::types::{
    CellNode, CellNumber, CellSymbol, DecodePoint, DecodedAnswer, DecodedCell, EmittedColumn,
    EmittedRow, NodeFile, ProjectedRows, QueryPlurality, RowKey, RowLimit, SkipReason, Skipped,
    Slot, TabularRow, Unknown, UnknownExplanation,
};
use crate::domain::admit::types::FlagState;
use instrumentation::Instruments;
use ryo_engine::answers::interface::AnswersServicePort;
use ryo_engine::answers::types::{AnswerWord, AnswerWords, AnswerWordsRead};
use ryo_engine::cross_file::types::{CrossFilePartial, PartialPlace};
use ryo_engine::scan::types::{PartialRead, PartialRelation};
use ryo_language::author::types::FilePath;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::terms::types::Symbol;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Offset, RowCount, RowNumber,
};
use ryo_tree::locate::types::{Line, LineColumn, Place};
use std::collections::{BTreeMap, BTreeSet};

/// Formats a [`PartialRead`] into a deterministic human-readable explanation.
#[must_use = "attach the formatted partial-read explanation to an Unknown record"]
fn format_partial_read(partial: &PartialRead) -> UnknownExplanation {
    let relation_text = match &partial.relation {
        PartialRelation::Catalog(relation) => format!("{relation:?}"),
        PartialRelation::Named(name) => name.as_ref().to_owned(),
    };
    let cause_text = partial.cause.as_ref();
    if cause_text.is_empty() {
        UnknownExplanation::from(format!("partial relation `{relation_text}`"))
    } else {
        UnknownExplanation::from(format!("partial relation `{relation_text}`: {cause_text}"))
    }
}

/// Pure answer decoding and row projection service bound to an answer-word resolver and recorder.
#[derive(Clone, Debug)]
pub(super) struct DecodeService<A, I> {
    /// Engine answer-word resolver decoding `File`, `Symbol`, and `Node` cells.
    answers: A,
    /// Measurement adapter bound by the composing root.
    instruments: I,
}

impl<A, I> DecodeService<A, I>
where
    A: AnswersServicePort,
    I: Instruments,
{
    /// Bind the answer-word resolver and measurement adapter at construction.
    pub(super) const fn new(answers: A, instruments: I) -> Self {
        Self {
            answers,
            instruments,
        }
    }

    /// Decodes one typed [`CellWord`] under an acquired [`AnswerWordsRead`] guard.
    ///
    /// Only kinds that define a null/absent sentinel (`File`, `Symbol`, `Node`, `Span`, `Flag`) map
    /// their sentinel to [`Slot::Nothing`]; [`CellKind::Number`] decodes every 64-bit pattern
    /// directly as a signed integer so `-1` (`u64::MAX`) never becomes `Slot::Nothing`.
    #[must_use = "store or inspect the decoded cell slot"]
    fn decode_cell(&self, kind: CellKind, word: CellWord, words: &AnswerWordsRead<'_>) -> Slot {
        let raw = u64::from(word);
        let no_span_word = (u64::from(u32::from(ByteSpan::NO_SPAN.start)) << 32_u32)
            | u64::from(u32::from(ByteSpan::NO_SPAN.end));
        match kind {
            CellKind::File => {
                if raw == NULL_CELL_WORD || raw == u64::from(u32::from(FileId::NO_FILE)) {
                    return Slot::Nothing;
                }
                match self.answers.path(words, word) {
                    AnswerWord::Known(text) => {
                        Slot::Value(DecodedCell::File(FilePath::from(String::from(text))))
                    }
                    AnswerWord::Unknown => Slot::Nothing,
                }
            }
            CellKind::Symbol => {
                if raw == NULL_CELL_WORD || raw == u64::from(u32::from(Symbol::NO_SYMBOL)) {
                    return Slot::Nothing;
                }
                match self.answers.text(words, word) {
                    AnswerWord::Known(text) => {
                        Slot::Value(DecodedCell::Symbol(CellSymbol::from(String::from(text))))
                    }
                    AnswerWord::Unknown => Slot::Nothing,
                }
            }
            CellKind::Node => {
                if raw == NULL_CELL_WORD {
                    Slot::Nothing
                } else {
                    let file_word = CellWord::from(raw >> 32_u32);
                    let file = match self.answers.path(words, file_word) {
                        AnswerWord::Known(path) => {
                            NodeFile::Known(FilePath::from(String::from(path)))
                        }
                        AnswerWord::Unknown => NodeFile::Unknown,
                    };
                    Slot::Value(DecodedCell::Node(CellNode {
                        id: NodeId::from(raw),
                        file,
                    }))
                }
            }
            CellKind::Span => {
                if raw == NULL_CELL_WORD || raw == no_span_word {
                    return Slot::Nothing;
                }
                let start = u32::from(CellWord::from(raw).high());
                let end = u32::from(CellWord::from(raw).low());
                Slot::Value(DecodedCell::Span(ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                }))
            }
            CellKind::Number => {
                Slot::Value(DecodedCell::Number(CellNumber::from(raw.cast_signed())))
            }
            CellKind::Flag => {
                if raw == NULL_CELL_WORD {
                    Slot::Nothing
                } else {
                    Slot::Value(DecodedCell::Flag(if raw == 0_u64 {
                        FlagState::Lowered
                    } else {
                        FlagState::Raised
                    }))
                }
            }
        }
    }
}

/// Borrowed answer-table reader binding a [`DecodeService`] owner and one stored answer table.
pub(super) struct DecodeTableReader<'a, D, T> {
    /// Owning decoder service supplying answer-word resolution.
    decoder: &'a D,
    /// Borrowed stored answer table to decode.
    table: &'a T,
}

impl<'a, D, T> DecodeTableReader<'a, D, T> {
    /// Bind the owning decoder service and stored answer table for one decode pass.
    pub(super) const fn with(decoder: &'a D, table: &'a T) -> Self {
        Self { decoder, table }
    }
}

impl<'a, D, T> From<(&'a D, &'a T)> for DecodeTableReader<'a, D, T> {
    fn from((decoder, table): (&'a D, &'a T)) -> Self {
        Self::with(decoder, table)
    }
}

impl<A, I, T> DecodeTableServicePort for DecodeTableReader<'_, DecodeService<A, I>, T>
where
    A: AnswersServicePort,
    I: Instruments,
    T: StoredReadServicePort,
{
    fn decode_answers(
        &self,
        rule: &RuleId,
        emit: &PlanEmit,
        shape: &Shape,
        words: &AnswerWords,
    ) -> DecodedEmittedRows {
        let row_total = usize::from(self.table.rows());
        if row_total == 0_usize {
            return DecodedEmittedRows::default();
        }
        let cols = shape.as_ref();
        let payload_width = cols.len();
        let total_width = usize::from(self.table.width());
        let has_location = total_width >= payload_width.saturating_add(2_usize);

        let key_indices: Vec<usize> = emit
            .key
            .iter()
            .filter_map(|key_name| cols.iter().position(|col| col.name == *key_name))
            .collect();
        let subject_idx = usize::try_from(u32::from(emit.subject_column)).unwrap_or(usize::MAX);

        let guard = self.decoder.answers.read(words);
        let mut emitted = Vec::with_capacity(row_total);

        for row_idx in 0_usize..row_total {
            let row_num = RowNumber::from(ryo_table::table::types::Count::from(row_idx).ordinal());
            let mut decoded_cols = Vec::with_capacity(payload_width);
            let mut slots = Vec::with_capacity(payload_width);

            for (col_idx, col_decl) in cols.iter().enumerate() {
                let col_num =
                    ColumnNumber::from(ryo_table::table::types::Count::from(col_idx).ordinal());
                let cell_word = self.table.cell(row_num, col_num);
                let slot = self.decoder.decode_cell(col_decl.kind, cell_word, &guard);
                slots.push(slot.clone());
                decoded_cols.push(EmittedColumn {
                    name: col_decl.name.clone(),
                    value: slot,
                });
            }

            let subject = slots.get(subject_idx).cloned().unwrap_or(Slot::Nothing);
            let key_slots: Vec<Slot> = key_indices
                .iter()
                .map(|&idx| slots.get(idx).cloned().unwrap_or(Slot::Nothing))
                .collect();

            let place = if has_location {
                let line_col = ColumnNumber::from(
                    ryo_table::table::types::Count::from(payload_width).ordinal(),
                );
                let col_col = ColumnNumber::from(
                    ryo_table::table::types::Count::from(payload_width.saturating_add(1_usize))
                        .ordinal(),
                );
                match (
                    u32::try_from(u64::from(self.table.cell(row_num, line_col))),
                    u32::try_from(u64::from(self.table.cell(row_num, col_col))),
                ) {
                    (Ok(0), Ok(0)) | (Err(_), _) | (_, Err(_)) => Place::Missing,
                    (Ok(line), Ok(column)) => Place::At {
                        line: Line::from(line),
                        column: LineColumn::from(column),
                    },
                }
            } else {
                Place::Missing
            };

            emitted.push(EmittedRow {
                rule: rule.clone(),
                subject,
                key: RowKey(key_slots),
                place,
                columns: decoded_cols,
            });
        }

        DecodedEmittedRows(emitted)
    }

    fn decode_rows_answer(
        &self,
        rule: &RuleId,
        path: &FilePath,
        emit: &PlanEmit,
        shape: &Shape,
        words: &AnswerWords,
        partial: &[PartialRead],
    ) -> DecodedAnswer {
        DecodedAnswer {
            rows: self.decode_answers(rule, emit, shape, words).0,
            skipped: Vec::new(),
            unknowns: partial
                .iter()
                .map(|read| Unknown {
                    rule: rule.clone(),
                    path: path.clone(),
                    explanation: format_partial_read(read),
                })
                .collect(),
        }
    }
}

impl<A, I> DecodeServicePort for DecodeService<A, I>
where
    A: AnswersServicePort,
    I: Instruments,
{
    type Table<'a, T>
        = DecodeTableReader<'a, Self, T>
    where
        Self: 'a,
        T: StoredReadServicePort + 'a;

    fn decode_empty_answer(
        &self,
        rule: &RuleId,
        path: &FilePath,
        partial: &[PartialRead],
    ) -> DecodedAnswer {
        DecodedAnswer {
            rows: Vec::new(),
            skipped: Vec::new(),
            unknowns: partial
                .iter()
                .map(|read| Unknown {
                    rule: rule.clone(),
                    path: path.clone(),
                    explanation: format_partial_read(read),
                })
                .collect(),
        }
    }

    fn decode_syntax_rejected(&self, rule: &RuleId, path: &FilePath) -> DecodedAnswer {
        DecodedAnswer {
            rows: Vec::new(),
            skipped: vec![Skipped {
                rule: rule.clone(),
                path: path.clone(),
                reason: SkipReason::SyntaxError,
            }],
            unknowns: Vec::new(),
        }
    }

    fn append_cross_file_extras(
        &self,
        rule: &RuleId,
        skipped_paths: &[FilePath],
        partials: &[CrossFilePartial],
        decoded: &mut DecodedAnswer,
    ) {
        for skipped_path in skipped_paths {
            decoded.skipped.push(Skipped {
                rule: rule.clone(),
                path: skipped_path.clone(),
                reason: SkipReason::SyntaxError,
            });
        }
        for partial in partials {
            let path = match &partial.at {
                PartialPlace::Repository => FilePath::default(),
                PartialPlace::File(file_path) => file_path.clone(),
            };
            decoded.unknowns.push(Unknown {
                rule: rule.clone(),
                path,
                explanation: format_partial_read(&partial.read),
            });
        }
    }

    fn project_rows(
        &self,
        query_headings: &[QueryColumnHeadings],
        emitted: &[EmittedRow],
        limit: RowLimit,
        plurality: QueryPlurality,
    ) -> ProjectedRows {
        self.instruments.measure(DecodePoint::Project.into(), || {
            let mut unioned: Vec<ColumnName> = Vec::new();
            let mut seen: BTreeSet<ColumnName> = BTreeSet::new();
            for headings in query_headings {
                for heading in headings {
                    if seen.insert(heading.clone()) {
                        unioned.push(heading.clone());
                    }
                }
            }

            let mut columns: Vec<ColumnName> =
                Vec::with_capacity(unioned.len().saturating_add(3_usize));
            if plurality == QueryPlurality::Several {
                columns.push(ColumnName::from(RULE_HEADING.to_owned()));
            }
            columns.extend(unioned.iter().cloned());
            columns.push(ColumnName::from(LINE_HEADING.to_owned()));
            columns.push(ColumnName::from(COLUMN_HEADING.to_owned()));

            let total = RowCount::from(emitted.len());
            let keep_count = emitted.len().min(limit.0);
            let mut rows = Vec::with_capacity(keep_count);

            for item in emitted.iter().take(keep_count) {
                let by_name: BTreeMap<&ColumnName, &Slot> = item
                    .columns
                    .iter()
                    .map(|col| (&col.name, &col.value))
                    .collect();
                let mut cells = Vec::with_capacity(columns.len());
                if plurality == QueryPlurality::Several {
                    cells.push(Slot::Value(DecodedCell::Symbol(CellSymbol::from(
                        item.rule.to_string(),
                    ))));
                }
                for heading in &unioned {
                    let slot = by_name
                        .get(heading)
                        .map_or(Slot::Nothing, |value| (*value).clone());
                    cells.push(slot);
                }
                match item.place {
                    Place::At { line, column } => {
                        cells.push(Slot::Value(DecodedCell::Number(CellNumber::from(
                            i64::from(u32::from(line)),
                        ))));
                        cells.push(Slot::Value(DecodedCell::Number(CellNumber::from(
                            i64::from(u32::from(column)),
                        ))));
                    }
                    Place::Missing => {
                        cells.push(Slot::Nothing);
                        cells.push(Slot::Nothing);
                    }
                }
                rows.push(TabularRow { cells });
            }

            ProjectedRows {
                columns,
                rows,
                total,
                shown: RowCount::from(keep_count),
            }
        })
    }
}
