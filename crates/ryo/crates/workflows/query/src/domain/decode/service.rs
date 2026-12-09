//! Pure decoding of engine answers into emitted rows and tabular `rows` projections.

use super::constants::{COLUMN_HEADING, LINE_HEADING, NULL_CELL_WORD, RULE_HEADING};
use super::types::{
    Cell, DecodedAnswer, EmittedColumn, EmittedRow, ProjectedTable, QueryPlurality, RowKey,
    RowLimit, SkipReason, Skipped, Slot, TabularRow, Unknown,
};
use crate::domain::admit::types::FlagState;
use ryo_engine::{
    AnswerWord, AnswerWords, AnswerWordsRead, CrossFileAnswer, PartialPlace, PartialRead,
    PartialRelation, RuleAnswer,
};
use ryo_language::FilePath;
use ryo_plan::{PlanEmit, RuleId};
use ryo_relations::NodeId;
use ryo_table::table::service::columns as shape_columns;
use ryo_table::{
    ByteSpan, CellKind, CellWord, ColumnNumber, Offset, RowCount, RowNumber, Shape, StoredRead,
    Tables,
};
use ryo_tree::{Line, LineColumn, Place};
use std::collections::{BTreeMap, BTreeSet};

/// Decodes one typed [`CellWord`] under an acquired [`AnswerWordsRead`] guard.
#[must_use]
pub fn decode_cell(kind: CellKind, word: CellWord, words: &AnswerWordsRead<'_>) -> Slot {
    let raw = u64::from(word);
    if raw == NULL_CELL_WORD {
        return Slot::Nothing;
    }
    match kind {
        CellKind::File => match words.path(word) {
            AnswerWord::Known(text) => Slot::Value(Cell::File(FilePath::from(String::from(text)))),
            AnswerWord::Unknown => Slot::Nothing,
        },
        CellKind::Symbol => match words.text(word) {
            AnswerWord::Known(text) => Slot::Value(Cell::Symbol(String::from(text))),
            AnswerWord::Unknown => Slot::Nothing,
        },
        CellKind::Node => Slot::Value(Cell::Node(NodeId::from(raw))),
        CellKind::Span => {
            let start = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
            let end = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
            Slot::Value(Cell::Span(ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            }))
        }
        CellKind::Number => Slot::Value(Cell::Number(raw.cast_signed())),
        CellKind::Flag => Slot::Value(Cell::Flag(if raw == 0_u64 {
            FlagState::Lowered
        } else {
            FlagState::Raised
        })),
    }
}

/// Formats a [`PartialRead`] into a deterministic human-readable explanation.
#[must_use]
pub fn format_partial_read(partial: &PartialRead) -> String {
    let relation_text = match &partial.relation {
        PartialRelation::Catalog(relation) => format!("{relation:?}"),
        PartialRelation::Named(name) => name.as_ref().to_owned(),
    };
    let cause_text = partial.cause.as_ref();
    if cause_text.is_empty() {
        format!("partial relation `{relation_text}`")
    } else {
        format!("partial relation `{relation_text}`: {cause_text}")
    }
}

/// Decodes all rows of a packed [`StoredRead`] answer table using a single read guard on `words`.
#[must_use]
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

/// Decodes one per-file [`RuleAnswer`] into rows, skips, and unknowns.
///
/// # Errors
///
/// Returns the refusal diagnostic string when `answer` is [`RuleAnswer::Refused`].
pub fn decode_rule_answer<S>(
    rule: &RuleId,
    path: &FilePath,
    emit: &PlanEmit,
    shape: &Shape,
    answer: &RuleAnswer<S>,
) -> Result<DecodedAnswer, String>
where
    S: Tables,
{
    match answer {
        RuleAnswer::Empty { partial } => Ok(DecodedAnswer {
            rows: Vec::new(),
            skipped: Vec::new(),
            unknowns: partial
                .iter()
                .map(|read| Unknown {
                    rule: rule.clone(),
                    path: path.clone(),
                    reason: format_partial_read(read),
                })
                .collect(),
        }),
        RuleAnswer::Rows {
            rows,
            words,
            partial,
        } => Ok(DecodedAnswer {
            rows: decode_answers(rule, emit, shape, rows, words),
            skipped: Vec::new(),
            unknowns: partial
                .iter()
                .map(|read| Unknown {
                    rule: rule.clone(),
                    path: path.clone(),
                    reason: format_partial_read(read),
                })
                .collect(),
        }),
        RuleAnswer::SyntaxRejected => Ok(DecodedAnswer {
            rows: Vec::new(),
            skipped: vec![Skipped {
                rule: rule.clone(),
                path: path.clone(),
                reason: SkipReason::SyntaxError,
            }],
            unknowns: Vec::new(),
        }),
        RuleAnswer::Refused(refusal) => Err(refusal.to_string()),
    }
}

/// Decodes one [`CrossFileAnswer`] into rows, skips, and attributed unknowns.
///
/// # Errors
///
/// Returns the refusal diagnostic string when `closed.answer` is [`RuleAnswer::Refused`].
pub fn decode_cross_file_answer<S>(
    rule: &RuleId,
    emit: &PlanEmit,
    shape: &Shape,
    closed: &CrossFileAnswer<S>,
) -> Result<DecodedAnswer, String>
where
    S: Tables,
{
    let repo_path = FilePath::default();
    let mut decoded = decode_rule_answer(rule, &repo_path, emit, shape, &closed.answer)?;
    for skipped_path in &closed.skipped {
        decoded.skipped.push(Skipped {
            rule: rule.clone(),
            path: skipped_path.clone(),
            reason: SkipReason::SyntaxError,
        });
    }
    for partial in &closed.partial {
        let path = match &partial.at {
            PartialPlace::Repository => FilePath::default(),
            PartialPlace::File(file_path) => file_path.clone(),
        };
        decoded.unknowns.push(Unknown {
            rule: rule.clone(),
            path,
            reason: format_partial_read(&partial.read),
        });
    }
    Ok(decoded)
}

/// Projects decoded [`EmittedRow`]s onto the unioned query headings with `RowLimit` truncation.
///
/// Headings are unioned once in query order even when `emitted` is empty. For
/// [`QueryPlurality::Several`], `"rule"` is prefixed before the unioned headings; `"line"` and
/// `"column"` are always appended at the end. Missing cells are filled with [`Slot::Nothing`].
#[must_use]
pub fn project_rows(
    query_headings: &[Vec<String>],
    emitted: &[EmittedRow],
    limit: RowLimit,
    plurality: QueryPlurality,
) -> ProjectedTable {
    let mut unioned: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for headings in query_headings {
        for heading in headings {
            if seen.insert(heading.clone()) {
                unioned.push(heading.clone());
            }
        }
    }

    let mut columns: Vec<String> = Vec::with_capacity(unioned.len().saturating_add(3_usize));
    if plurality == QueryPlurality::Several {
        columns.push(RULE_HEADING.to_owned());
    }
    columns.extend(unioned.iter().cloned());
    columns.push(LINE_HEADING.to_owned());
    columns.push(COLUMN_HEADING.to_owned());

    let total = RowCount::from(emitted.len());
    let keep_count = emitted.len().min(limit.0);
    let mut rows = Vec::with_capacity(keep_count);

    for item in emitted.iter().take(keep_count) {
        let by_name: BTreeMap<&str, &Slot> = item
            .columns
            .iter()
            .map(|col| (col.name.as_ref(), &col.value))
            .collect();
        let mut cells = Vec::with_capacity(columns.len());
        if plurality == QueryPlurality::Several {
            cells.push(Slot::Value(Cell::Symbol(item.rule.to_string())));
        }
        for heading in &unioned {
            let slot = by_name
                .get(heading.as_str())
                .map_or(Slot::Nothing, |value| (*value).clone());
            cells.push(slot);
        }
        match item.place {
            Place::At { line, column } => {
                cells.push(Slot::Value(Cell::Number(i64::from(u32::from(line)))));
                cells.push(Slot::Value(Cell::Number(i64::from(u32::from(column)))));
            }
            Place::Missing => {
                cells.push(Slot::Nothing);
                cells.push(Slot::Nothing);
            }
        }
        rows.push(TabularRow { cells });
    }

    ProjectedTable {
        columns,
        rows,
        total,
        shown: RowCount::from(keep_count),
    }
}
