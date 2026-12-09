//! Answer publication (`AnswerTable::publish`) and certified location emission (`publish_locations`).

use super::schema::{
    LocatedBatch, RowAdmission, TypedCandidate, TypedWord, emit_candidates, retain_candidates,
    subject_admitted, type_cell,
};
use super::types::{AbsentWord, AnswerEmit, AnswerPlace, AnswerTable, AnswerWords, RowKeeping};
use crate::scan::constants::{
    FINDING_NO_SOURCE_ORIGIN, LOCATION_FILE_COLUMN, LOCATION_NODE_COLUMN, LOCATION_SPAN_COLUMN,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::types::LocatedNodes;
use ryo_language::{SourcePath, ToolMessage};
use ryo_operators::{FileBuffers, NodeTable, PreparedProgram};
use ryo_relations::FileId;
use ryo_symbols::Lookup;
use ryo_table::{
    ByteSpan, CellKind, ColumnName, ColumnNumber, RowNumber, Shape, ShapeColumn, StoredRead as _,
    Tables,
};
use ryo_tree::{FileTree, Line, LineColumn, Locate, Place, PlaceBytes, TreeRead as _};

/// Context for direct publication of screen-certified [`LocatedNodes`].
pub(crate) struct CertifiedLocationContext<'a> {
    /// Proved tree positions and emitted location columns.
    pub located: LocatedNodes<'a>,
    /// Subject column ordinal in the emitted location shape.
    pub subject: ColumnNumber,
    /// Deduplication key column ordinals in the emitted location shape.
    pub keys: &'a [ColumnNumber],
    /// Row retention policy.
    pub rows: RowKeeping,
    /// Visited file identifier.
    pub file: FileId,
    /// Run-wide repository paths.
    pub paths: &'a [SourcePath<'a>],
    /// Lent file syntax tree.
    pub tree: &'a FileTree,
    /// Raw source bytes for line/column placement.
    pub source_bytes: FileBytes<'a>,
}

impl<S> AnswerTable<S>
where
    S: Tables,
{
    /// Resolves the bound emit node, types every admitted candidate, deduplicates, locates, and packs answers.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Answer`] if symbol UTF-8 or file-origin resolution fails, or
    /// propagates any refusal returned by `place`.
    #[expect(
        clippy::too_many_arguments,
        reason = "Public AnswerTable::publish contract specifies these eight arguments."
    )]
    pub fn publish<L>(
        words: &AnswerWords,
        buffers: &mut FileBuffers<S>,
        plan: &PreparedProgram,
        emit: AnswerEmit<'_>,
        absent: AbsentWord,
        source: &L,
        paths: &[SourcePath<'_>],
        place: impl FnMut(RowNumber) -> Result<AnswerPlace, FileRefusal>,
    ) -> Result<S::Answers, FileRefusal>
    where
        L: Lookup,
    {
        let shape = ryo_operators::prepare::service::shape(plan, emit.bound.node);
        let columns = ryo_table::table::service::columns(shape);
        let handle = match ryo_operators::run::service::table(buffers, emit.bound.node) {
            NodeTable::Absent | NodeTable::Empty => {
                return emit_candidates(buffers, shape, Vec::new(), place);
            }
            NodeTable::Materialized(table) => table,
        };
        let candidates = {
            let reader = ryo_operators::run::service::read(buffers, &handle);
            let row_count = usize::from(reader.rows());
            let width = columns.len();
            let subj_idx = usize::try_from(u32::from(emit.bound.subject)).unwrap_or(usize::MAX);
            let subj_kind = match columns.get(subj_idx) {
                Some(col) => col.kind,
                None => CellKind::Number,
            };
            words.with_write(|dict| -> Result<Vec<TypedCandidate>, FileRefusal> {
                let mut typed_rows = Vec::with_capacity(row_count);
                for row_idx in 0_usize..row_count {
                    let row_num = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                    let subj_cell = reader.cell(row_num, emit.bound.subject);
                    if subject_admitted(emit.admitted, subj_kind, subj_cell, emit.origin)
                        == RowAdmission::Skipped
                    {
                        continue;
                    }
                    let mut values = Vec::with_capacity(width);
                    for (col_idx, col) in columns.iter().enumerate() {
                        let col_num =
                            ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
                        let cell = reader.cell(row_num, col_num);
                        let typed =
                            type_cell(col.kind, cell, emit.origin, absent, source, paths, dict)?;
                        values.push(typed);
                    }
                    typed_rows.push(TypedCandidate {
                        row: row_num,
                        words: values.into_boxed_slice(),
                    });
                }
                Ok(retain_candidates(
                    typed_rows,
                    emit.rows,
                    emit.bound.subject,
                    &emit.bound.key,
                    columns,
                    dict,
                ))
            })?
        };
        emit_candidates(buffers, shape, candidates, place)
    }
}

/// Builds the answer schema for a certified [`LocatedNodes`] emit.
fn location_shape(columns: &[LocationColumn]) -> Shape {
    let shape_cols: Vec<ShapeColumn> = columns
        .iter()
        .map(|col| match col {
            LocationColumn::File => ShapeColumn {
                name: ColumnName::from(LOCATION_FILE_COLUMN.to_owned()),
                kind: CellKind::File,
            },
            LocationColumn::Span => ShapeColumn {
                name: ColumnName::from(LOCATION_SPAN_COLUMN.to_owned()),
                kind: CellKind::Span,
            },
            LocationColumn::Node => ShapeColumn {
                name: ColumnName::from(LOCATION_NODE_COLUMN.to_owned()),
                kind: CellKind::Node,
            },
        })
        .collect();
    Shape::from(shape_cols)
}

/// Resolves one certified row span into its 1-based line and column placement.
fn locate_span<L>(span: ByteSpan, source_bytes: FileBytes<'_>, locator: &mut L) -> AnswerPlace
where
    L: Locate,
{
    let raw_bytes: &[u8] = source_bytes.into();
    let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
    if end <= raw_bytes.len()
        && let Place::At { line, column } =
            locator.place_of(PlaceBytes::from(raw_bytes), span.start)
    {
        return AnswerPlace { line, column };
    }
    AnswerPlace {
        line: Line::from(0_u32),
        column: LineColumn::from(0_u32),
    }
}

/// Publishes a screen-certified `ExactCandidate` directly from proved tree positions.
///
/// # Errors
///
/// Returns [`FileRefusal::Answer`] if `ctx.file` has no source path in `ctx.paths`.
pub(crate) fn publish_locations<S, L>(
    words: &AnswerWords,
    buffers: &mut FileBuffers<S>,
    ctx: &CertifiedLocationContext<'_>,
    locator: &mut L,
) -> Result<S::Answers, FileRefusal>
where
    S: Tables,
    L: Locate,
{
    let shape = location_shape(ctx.located.columns);
    let shape_columns = ryo_table::table::service::columns(&shape);
    let file_idx = usize::try_from(u32::from(ctx.file)).unwrap_or(usize::MAX);
    let Some(&path) = ctx.paths.get(file_idx) else {
        return Err(FileRefusal::Answer(ToolMessage::from(
            FINDING_NO_SOURCE_ORIGIN.to_owned(),
        )));
    };
    let batch = words.with_write(|dict| -> Result<LocatedBatch, FileRefusal> {
        let origin = dict.intern_path(path).map_err(FileRefusal::Answer)?;
        let mut typed_rows = Vec::new();
        let mut row_spans = Vec::new();
        for pos in ctx.located.nodes.iter() {
            let span = ctx.tree.span_of(pos);
            let mut values = Vec::with_capacity(ctx.located.columns.len());
            for col in ctx.located.columns {
                let raw = match col {
                    LocationColumn::File => u64::from(u32::from(origin)),
                    LocationColumn::Span => {
                        (u64::from(u32::from(span.start)) << 32_u32)
                            | u64::from(u32::from(span.end))
                    }
                    LocationColumn::Node => {
                        (u64::from(u32::from(origin)) << 32_u32) | u64::from(u32::from(pos))
                    }
                };
                values.push(TypedWord::from(raw));
            }
            let row_num = RowNumber::from(u32::try_from(row_spans.len()).unwrap_or(u32::MAX));
            row_spans.push(span);
            typed_rows.push(TypedCandidate {
                row: row_num,
                words: values.into_boxed_slice(),
            });
        }
        let candidates = retain_candidates(
            typed_rows,
            ctx.rows,
            ctx.subject,
            ctx.keys,
            shape_columns,
            dict,
        );
        Ok(LocatedBatch {
            candidates,
            spans: row_spans,
        })
    })?;
    emit_candidates(buffers, &shape, batch.candidates, |row_num| {
        let idx = usize::try_from(u32::from(row_num)).unwrap_or(usize::MAX);
        let place = match batch.spans.get(idx) {
            Some(&span) => locate_span(span, ctx.source_bytes, locator),
            None => AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            },
        };
        Ok(place)
    })
}
