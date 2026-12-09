//! Answer row location (`locate_answer_row`), file-local emit publication (`publish_local_emit`),
//! and [`IncompleteRead`] assembly for `restrict_uncertain`.

use crate::scan::concepts::answers::types::{
    AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerWords, NodeOrigin, RowKeeping,
};
use crate::scan::concepts::completeness::service::{EmptinessProof, covered_empty};
use crate::scan::concepts::completeness::types::{IncompleteRead, IncompleteScope};
use crate::scan::concepts::crossing_origins::service::table_row_count;
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer};
use crate::scan::constants::{EXECUTE_RULE_COVERED_EMPTY, EXECUTE_RULE_LOCATE, NULL_WORD};
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use instrumentation::{Instruments, Off};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{SourcePath, WalkEngine};
use ryo_operators::{
    BoundSource, FileBuffers, HostedNumber, NodeTable, OperatorCatalog as _,
    OperatorCatalogService, OperatorName, PlanNodeId, PreparedProgram,
};
use ryo_programs::BoundEmit;
use ryo_relations::{Catalog, FileId, LanguageName, Relation, RelationName, RowScope, TreeReading};
use ryo_symbols::Dictionary;
use ryo_table::{
    ByteSpan, CellKind, ColumnNumber, Offset, Position, RowNumber, Shape, StoredRead as _, Tables,
};
use ryo_tree::{FileTree, Line, LineColumn, Locate, Place, PlaceBytes, Presence, TreeRead as _};

/// Borrowed per-rule evaluation context shared between rule evaluation and emit publication.
pub(crate) struct NodeEvalContext<'a, S>
where
    S: Tables,
{
    /// Visited file identifier.
    pub file: FileId,
    /// Repository-relative path.
    pub path: SourcePath<'a>,
    /// Raw file source bytes.
    pub source_bytes: FileBytes<'a>,
    /// Lent or empty syntax tree.
    pub tree: &'a FileTree,
    /// File extent bounds.
    pub bounds: ExtentBounds,
    /// Producing language name.
    pub language_name: &'a LanguageName,
    /// Active walk engine for expansion lookups.
    pub walk: Option<&'a dyn WalkEngine>,
    /// Prepared immutable group.
    pub group: &'a PreparedGroup,
    /// Lightweight store handle.
    pub reader_store: &'a S,
    /// Host tables by number.
    pub hosted: &'a FxHashMap<HostedNumber, Result<S::Table, FileRefusal>>,
    /// Language-declared named tables.
    pub named_tables: &'a FxHashMap<RelationName, S::Table>,
    /// Language-declared named table refusals.
    pub named_errors: &'a FxHashMap<RelationName, FileRefusal>,
    /// Selected project layout tables.
    pub project_tables: &'a FxHashMap<RelationName, S::Table>,
    /// Whether syntax recovery left the file incomplete.
    pub syntax_rejected: Presence,
    /// Run-wide paths.
    pub paths: &'a [SourcePath<'a>],
}

/// Records one `(input, scope)` pair in `out` if not already present.
fn push_incomplete(
    seen: &mut FxHashSet<IncompleteRead>,
    out: &mut Vec<IncompleteRead>,
    input: PlanNodeId,
    scope: IncompleteScope,
) {
    let entry = IncompleteRead { input, scope };
    if seen.insert(entry) {
        out.push(entry);
    }
}

/// Computes the uncertainty scope for a catalog relation read on `file`.
fn catalog_scope<Cat>(catalog: &Cat, relation: Relation, file: FileId) -> IncompleteScope
where
    Cat: Catalog,
{
    if catalog.scope_of(relation) == RowScope::Project {
        IncompleteScope::Repository
    } else {
        IncompleteScope::File(file)
    }
}

/// Builds [`IncompleteRead`] entries for every partial or syntax-incomplete input reaching `root`.
#[must_use = "Pass the built IncompleteRead slice to run_node_with_optional_restriction."]
pub(crate) fn build_incomplete_reads<Cat>(
    plan: &PreparedProgram,
    root: PlanNodeId,
    catalog: &Cat,
    file: FileId,
    syntax_rejected: Presence,
    partials: &[PartialRead],
) -> Vec<IncompleteRead>
where
    Cat: Catalog,
{
    if partials.is_empty() && syntax_rejected == Presence::Absent {
        return Vec::new();
    }
    let mut partial_catalog: FxHashSet<Relation> = FxHashSet::default();
    let mut partial_names: FxHashSet<RelationName> = FxHashSet::default();
    for partial in partials {
        if let Some(rel) = partial.catalog_relation() {
            let _inserted = partial_catalog.insert(rel);
        }
        if let Some(name) = partial.named_relation() {
            let _inserted = partial_names.insert(name.clone());
        }
    }
    let mut visited: FxHashSet<PlanNodeId> = FxHashSet::default();
    let mut stack = vec![root];
    let mut seen_out: FxHashSet<IncompleteRead> = FxHashSet::default();
    let mut out = Vec::new();
    let ops = OperatorCatalogService::new(Off);
    while let Some(node_id) = stack.pop() {
        if !visited.insert(node_id) {
            continue;
        }
        for &src in ryo_operators::prepare::service::inputs(plan, node_id) {
            stack.push(src);
        }
        for source in ryo_operators::prepare::service::sources(plan, node_id) {
            match source {
                BoundSource::Tree { relation, .. } => {
                    if syntax_rejected == Presence::Present {
                        push_incomplete(
                            &mut seen_out,
                            &mut out,
                            node_id,
                            IncompleteScope::File(file),
                        );
                    }
                    let rel_name: &str = catalog.name(*relation).into();
                    if partial_catalog.contains(relation)
                        || partial_names.iter().any(|name| name.as_ref() == rel_name)
                    {
                        let scope = catalog_scope(catalog, *relation, file);
                        push_incomplete(&mut seen_out, &mut out, node_id, scope);
                    }
                }
                BoundSource::Catalog { relation, .. } => {
                    let rel_name: &str = catalog.name(*relation).into();
                    if partial_catalog.contains(relation)
                        || partial_names.iter().any(|name| name.as_ref() == rel_name)
                    {
                        let scope = catalog_scope(catalog, *relation, file);
                        push_incomplete(&mut seen_out, &mut out, node_id, scope);
                    }
                    if syntax_rejected == Presence::Present
                        && catalog.tree_reading(*relation) != TreeReading::Filled
                    {
                        push_incomplete(
                            &mut seen_out,
                            &mut out,
                            node_id,
                            IncompleteScope::File(file),
                        );
                    }
                }
                BoundSource::Other => {
                    if !partial_names.is_empty()
                        && ops.name(ryo_operators::prepare::service::call(plan, node_id))
                            == OperatorName::Base
                    {
                        push_incomplete(
                            &mut seen_out,
                            &mut out,
                            node_id,
                            IncompleteScope::File(file),
                        );
                    }
                }
                BoundSource::Node(_) => {}
            }
        }
    }
    out
}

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
    reason = "Local emit publication needs instruments, plan, emit descriptor, partials, context, buffers, dictionary, answer words, and locator."
)]
pub(crate) fn publish_local_emit<I, S, L>(
    instruments: &I,
    plan: &PreparedProgram,
    emit_desc: &BoundEmit,
    rows: RowKeeping,
    mut partials: Vec<PartialRead>,
    ctx: &NodeEvalContext<'_, S>,
    buffers: &mut FileBuffers<S>,
    dictionary: &Dictionary,
    answer_words: &AnswerWords,
    locator: &mut L,
) -> RuleAnswer<S>
where
    I: Instruments,
    S: Tables,
    L: Locate,
{
    let loc_start = instruments.enter(EXECUTE_RULE_LOCATE);
    let shape = ryo_operators::prepare::service::shape(plan, emit_desc.node);
    let table_handle = ryo_operators::run::service::table(buffers, emit_desc.node);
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
            let row_count = usize::from(table_row_count(buffers, &table));
            let mut places = Vec::with_capacity(row_count);
            for row_idx in 0_usize..row_count {
                let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                places.push(locate_answer_row(
                    buffers,
                    &table,
                    shape,
                    rn,
                    ctx.tree,
                    ctx.source_bytes,
                    locator,
                ));
            }
            AnswerTable::<S>::publish(
                answer_words,
                buffers,
                plan,
                AnswerEmit {
                    bound: emit_desc,
                    rows,
                    admitted: AdmittedFiles::Every,
                    origin: NodeOrigin::File(ctx.file),
                },
                ctx.group.absent,
                dictionary,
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
            words: answer_words.clone(),
            partial: partials,
        },
        Ok(_) => RuleAnswer::Empty { partial: partials },
        Err(refusal) => RuleAnswer::Refused(refusal),
    }
}
