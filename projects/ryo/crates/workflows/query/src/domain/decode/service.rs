//! Pure decoding of engine answers into emitted rows and tabular `rows` projections.

use super::constants::{COLUMN_HEADING, LINE_HEADING, NULL_CELL_WORD, RULE_HEADING};
use super::types::{
    Cell, CellNode, CellNumber, CellSymbol, DecodedAnswer, EmittedColumn, EmittedRow, NodeFile,
    ProjectedRows, QueryPlurality, RowKey, RowLimit, SkipReason, Skipped, Slot, TabularRow,
    Unknown, UnknownExplanation,
};
use crate::domain::admit::types::FlagState;
use ryo_engine::{
    AnswerWord, AnswerWords, AnswerWordsRead, CrossFilePartial, PartialPlace, PartialRead,
    PartialRelation,
};
use ryo_language::FilePath;
use ryo_plan::lower::types::{PlanEmit, RuleId};
use ryo_relations::{NO_FILE, NO_SYMBOL, cells::types::NodeId};
use ryo_table::table::service::columns as shape_columns;
use ryo_table::{table::{types::{ByteSpan, CellKind, CellWord, ColumnName, Offset, RowCount, RowNumber}, schema::{ColumnNumber, Shape}}, stored_read::interface::StoredReadServicePort as StoredRead};
use ryo_tree::locate::types::{Line, LineColumn, Place};
use std::collections::{BTreeMap, BTreeSet};

/// Decodes one typed [`CellWord`] under an acquired [`AnswerWordsRead`] guard.
///
/// Only kinds that define a null/absent sentinel (`File`, `Symbol`, `Node`, `Span`, `Flag`) map
/// their sentinel to [`Slot::Nothing`]; [`CellKind::Number`] decodes every 64-bit pattern
/// directly as a signed integer so `-1` (`u64::MAX`) never becomes `Slot::Nothing`.
#[must_use = "store or inspect the decoded cell slot"]
fn decode_cell(kind: CellKind, word: CellWord, words: &AnswerWordsRead<'_>) -> Slot {
    let raw = u64::from(word);
    let no_span_word =
        (u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.start)) << 32_u32) | u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.end));
    match kind {
        CellKind::File => {
            if raw == NULL_CELL_WORD || raw == u64::from(u32::from(NO_FILE)) {
                return Slot::Nothing;
            }
            match words.path(word) {
                AnswerWord::Known(text) => {
                    Slot::Value(Cell::File(FilePath::from(String::from(text))))
                }
                AnswerWord::Unknown => Slot::Nothing,
            }
        }
        CellKind::Symbol => {
            if raw == NULL_CELL_WORD || raw == u64::from(u32::from(NO_SYMBOL)) {
                return Slot::Nothing;
            }
            match words.text(word) {
                AnswerWord::Known(text) => {
                    Slot::Value(Cell::Symbol(CellSymbol::from(String::from(text))))
                }
                AnswerWord::Unknown => Slot::Nothing,
            }
        }
        CellKind::Node => {
            if raw == NULL_CELL_WORD {
                Slot::Nothing
            } else {
                let file_word = CellWord::from(raw >> 32_u32);
                let file = match words.path(file_word) {
                    AnswerWord::Known(path) => NodeFile::Known(FilePath::from(String::from(path))),
                    AnswerWord::Unknown => NodeFile::Unknown,
                };
                Slot::Value(Cell::Node(CellNode {
                    id: NodeId::from(raw),
                    file,
                }))
            }
        }
        CellKind::Span => {
            if raw == NULL_CELL_WORD || raw == no_span_word {
                return Slot::Nothing;
            }
            let start = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
            let end = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
            Slot::Value(Cell::Span(ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            }))
        }
        CellKind::Number => Slot::Value(Cell::Number(CellNumber::from(raw.cast_signed()))),
        CellKind::Flag => {
            if raw == NULL_CELL_WORD {
                Slot::Nothing
            } else {
                Slot::Value(Cell::Flag(if raw == 0_u64 {
                    FlagState::Lowered
                } else {
                    FlagState::Raised
                }))
            }
        }
    }
}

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

/// Decodes all rows of a packed [`StoredRead`] answer table using a single read guard on `words`.
#[must_use = "collect the decoded emitted rows into the query report"]
pub fn decode_answers<A>(
    rule: &RuleId,
    emit: &PlanEmit,
    shape: &Shape,
    answers: &A,
    words: &AnswerWords,
) -> Vec<EmittedRow>
where
    A: StoredRead,
{
    let row_total = usize::from(answers.rows());
    if row_total == 0_usize {
        return Vec::new();
    }
    let cols = shape_columns(shape);
    let payload_width = cols.len();
    let total_width = usize::from(answers.width());
    let has_location = total_width >= payload_width.saturating_add(2_usize);

    let key_indices: Vec<usize> = emit
        .key
        .iter()
        .filter_map(|key_name| cols.iter().position(|col| col.name == *key_name))
        .collect();
    let subject_idx = usize::try_from(u32::from(emit.subject_column)).unwrap_or(usize::MAX);

    let guard = words.read();
    let mut emitted = Vec::with_capacity(row_total);

    for row_idx in 0_usize..row_total {
        let row_num = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
        let mut decoded_cols = Vec::with_capacity(payload_width);
        let mut slots = Vec::with_capacity(payload_width);

        for (col_idx, col_decl) in cols.iter().enumerate() {
            let col_num = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
            let cell_word = answers.cell(row_num, col_num);
            let slot = decode_cell(col_decl.kind, cell_word, &guard);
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
            let line_col = ColumnNumber::from(u32::try_from(payload_width).unwrap_or(u32::MAX));
            let col_col = ColumnNumber::from(
                u32::try_from(payload_width.saturating_add(1_usize)).unwrap_or(u32::MAX),
            );
            let line_raw =
                u32::try_from(u64::from(answers.cell(row_num, line_col))).unwrap_or(0_u32);
            let col_raw = u32::try_from(u64::from(answers.cell(row_num, col_col))).unwrap_or(0_u32);
            if line_raw == 0_u32 && col_raw == 0_u32 {
                Place::Missing
            } else {
                Place::At {
                    line: Line::from(line_raw),
                    column: LineColumn::from(col_raw),
                }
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

    emitted
}

/// Decodes partial-evidence reads from an empty rule answer into [`DecodedAnswer`].
#[must_use = "collect the decoded unknowns into the query report"]
pub fn decode_empty_answer(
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

/// Decodes a `Rows` answer table and its partial reads into [`DecodedAnswer`].
#[must_use = "collect the decoded rows and unknowns into the query report"]
pub fn decode_rows_answer(
    rule: &RuleId,
    path: &FilePath,
    emit: &PlanEmit,
    shape: &Shape,
    rows: &impl StoredRead,
    words: &AnswerWords,
    partial: &[PartialRead],
) -> DecodedAnswer {
    DecodedAnswer {
        rows: decode_answers(rule, emit, shape, rows, words),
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

/// Decodes a syntax-rejected file outcome into a [`DecodedAnswer`] carrying one skip entry.
#[must_use = "collect the syntax skip entry into the query report"]
pub fn decode_syntax_rejected(rule: &RuleId, path: &FilePath) -> DecodedAnswer {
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

/// Appends cross-file skipped file paths and attributed partial reads onto `decoded`.
pub fn append_cross_file_extras(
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

/// Projects decoded [`EmittedRow`]s onto the unioned query headings with `RowLimit` truncation.
///
/// Headings are unioned once in query order even when `emitted` is empty. For
/// [`QueryPlurality::Several`], `"rule"` is prefixed before the unioned headings; `"line"` and
/// `"column"` are always appended at the end. Missing cells are filled with [`Slot::Nothing`].
#[must_use = "return the projected rows inside a RunReport"]
pub fn project_rows(
    query_headings: &[Vec<ColumnName>],
    emitted: &[EmittedRow],
    limit: RowLimit,
    plurality: QueryPlurality,
) -> ProjectedRows {
    let mut unioned: Vec<ColumnName> = Vec::new();
    let mut seen: BTreeSet<ColumnName> = BTreeSet::new();
    for headings in query_headings {
        for heading in headings {
            if seen.insert(heading.clone()) {
                unioned.push(heading.clone());
            }
        }
    }

    let mut columns: Vec<ColumnName> = Vec::with_capacity(unioned.len().saturating_add(3_usize));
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
            cells.push(Slot::Value(Cell::Symbol(CellSymbol::from(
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
                cells.push(Slot::Value(Cell::Number(CellNumber::from(i64::from(
                    u32::from(line),
                )))));
                cells.push(Slot::Value(Cell::Number(CellNumber::from(i64::from(
                    u32::from(column),
                )))));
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
}

/// Project the emitted rows onto their union of headings.
pub(crate) struct RowProjector<I> {
    /// Measurement adapter bound by the use case.
    instruments: I,
}

impl<I> RowProjector<I>
where
    I: instrumentation::Instruments,
{
    /// Bind this owner to the caller's measurement adapter.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Project the emitted rows onto their union of headings.
    pub(crate) fn project_rows(
        &self,
        query_headings: &[Vec<ColumnName>],
        emitted: &[EmittedRow],
        limit: RowLimit,
        plurality: QueryPlurality,
    ) -> ProjectedRows {
        self.instruments.measure(
            crate::domain::decode::types::DecodePoint::Project.into(),
            || project_rows(query_headings, emitted, limit, plurality),
        )
    }
}
