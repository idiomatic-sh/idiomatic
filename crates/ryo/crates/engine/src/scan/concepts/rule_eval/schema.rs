//! Answer row location (`locate_answer_row`) and file-local emit publication (`publish_local_emit`).

use super::service::NodeEvalContext;
use crate::scan::concepts::answers::types::{
    AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, NodeOrigin, RowKeeping,
};
use crate::scan::concepts::completeness::service::{EmptinessProof, covered_empty};
use crate::scan::concepts::crossing_origins::service::table_row_count;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer};
use crate::scan::constants::{EXECUTE_RULE_COVERED_EMPTY, EXECUTE_RULE_LOCATE, NULL_WORD};
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use ryo_operators::{FileBuffers, NodeTable, PreparedProgram};
use ryo_programs::BoundEmit;
use ryo_table::{
    ByteSpan, CellKind, ColumnNumber, Offset, Position, RowNumber, Shape, StoredRead as _, Tables,
};
use ryo_tree::{FileTree, Line, LineColumn, Locate, Place, PlaceBytes, TreeRead as _};

/// Locates one published row by reading its first `Span` or `Node` column.
#[must_use = "Pass the located AnswerPlace into AnswerTable::publish."]
pub(crate) fn locate_answer_row<S, L>(
    buffers: &mut FileBuffers<S>,
    table: &S::Table,
    shape: &Shape,
    row: RowNumber,
    tree: &FileTree,
    source_bytes: FileBytes<'_>,
    locator: &mut L,
) -> AnswerPlace
where
    S: Tables,
    L: Locate,
{
    let raw_bytes: &[u8] = source_bytes.into();
    let columns = ryo_table::table::service::columns(shape);
    let reader = ryo_operators::run::service::read(buffers, table);
    for (idx, col) in columns.iter().enumerate() {
        let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let raw = u64::from(reader.cell(row, col_num));
        if raw == NULL_WORD {
            continue;
        }
        let span = match col.kind {
            CellKind::Span => {
                let start = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
                let end = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
                Some(ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                })
            }
            CellKind::Node => {
                let pos = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
                (usize::try_from(pos).unwrap_or(usize::MAX) < usize::from(tree.element_count()))
                    .then(|| tree.span_of(Position::from(pos)))
            }
            CellKind::File | CellKind::Symbol | CellKind::Number | CellKind::Flag => None,
        };
        if let Some(span) = span {
            let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
            if end <= raw_bytes.len()
                && let Place::At { line, column } =
                    locator.place_of(PlaceBytes::from(raw_bytes), span.start)
            {
                return AnswerPlace { line, column };
            }
        }
    }
    AnswerPlace {
        line: Line::from(0_u32),
        column: LineColumn::from(0_u32),
    }
}

/// Publishes one evaluated file-local emit node into a [`RuleAnswer`].
#[expect(
    clippy::too_many_arguments,
    reason = "Local emit publication needs instruments, plan, emit descriptor, partials, context, buffers, and locator."
)]
pub(crate) fn publish_local_emit<I, S, L>(
    instruments: &I,
    plan: &PreparedProgram,
    emit_desc: &BoundEmit,
    rows: RowKeeping,
    mut partials: Vec<PartialRead>,
    ctx: &NodeEvalContext<'_, S>,
    worker_group: &mut GroupWorkerState<S>,
    locator: &mut L,
) -> RuleAnswer<S>
where
    I: Instruments,
    S: Tables,
    L: Locate,
{
    let loc_start = instruments.enter(EXECUTE_RULE_LOCATE);
    let shape = ryo_operators::prepare::service::shape(plan, emit_desc.node);
    let table_handle = ryo_operators::run::service::table(&worker_group.buffers, emit_desc.node);
    let published = match table_handle {
        NodeTable::Absent | NodeTable::Empty => {
            let cov_empty_start = instruments.enter(EXECUTE_RULE_COVERED_EMPTY);
            if !partials.is_empty()
                && covered_empty(plan, emit_desc.node, |_| EmptinessProof::NotProved)
                    == EmptinessProof::ProvedEmpty
            {
                partials.clear();
            }
            instruments.leave(cov_empty_start, &[]);
            Ok(None)
        }
        NodeTable::Materialized(table) => {
            let row_count = usize::from(table_row_count(&mut worker_group.buffers, &table));
            let mut places = Vec::with_capacity(row_count);
            for row_idx in 0_usize..row_count {
                let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                places.push(locate_answer_row(
                    &mut worker_group.buffers,
                    &table,
                    shape,
                    rn,
                    ctx.tree,
                    ctx.source_bytes,
                    locator,
                ));
            }
            AnswerTable::<S>::publish(
                &worker_group.answer_words,
                &mut worker_group.buffers,
                plan,
                AnswerEmit {
                    bound: emit_desc,
                    rows,
                    admitted: AdmittedFiles::Every,
                    origin: NodeOrigin::File(ctx.file),
                },
                ctx.group.absent,
                &worker_group.dictionary,
                ctx.paths,
                |rn| {
                    let idx = usize::try_from(u32::from(rn)).unwrap_or(usize::MAX);
                    let place = match places.get(idx) {
                        Some(&entry) => entry,
                        None => AnswerPlace {
                            line: Line::from(0_u32),
                            column: LineColumn::from(0_u32),
                        },
                    };
                    Ok(place)
                },
            )
            .map(Some)
        }
    };
    instruments.leave(loc_start, &[]);
    match published {
        Ok(Some(ans)) if usize::from(ans.rows()) > 0_usize => RuleAnswer::Rows {
            rows: ans,
            words: worker_group.answer_words.clone(),
            partial: partials,
        },
        Ok(_) => RuleAnswer::Empty { partial: partials },
        Err(refusal) => RuleAnswer::Refused(refusal),
    }
}
