//! Exact-certificate derivation from prepared step summaries and output shapes.

use super::types::{ExactColumn, ExactField, LocationColumn, RowDerivation, TreeDepth};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, ExactEligibility, FactSlot, NEED_EMPTY, NeedId, RootCertificate,
    RootIndex, TargetOffer, WitnessProgram,
};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{
    BoundSource, ColumnOrigin, Gate, InputNumber, OperatorCatalog as _, OperatorCatalogService,
    OperatorName, PlanNodeId, PreparedProgram, RowFailure, TreeForm,
};
use ryo_relations::{Catalog, Expansions, Relation, TreeCoverage};
use ryo_table::{CellKind, ColumnNumber, Shape};

/// Physical column index of `text` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_TEXT_COLUMN: u32 = 2_u32;

/// Provenance of a tested input column traced backwards through `ColumnOrigin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColumnProvenance {
    /// Unmodified own-tree source text (`TreeForm::Elements`, physical column 2).
    SourceText,
    /// Unmodified filled catalog relation column.
    FactColumn {
        /// Catalog relation supplying the column.
        relation: Relation,
        /// Physical column ordinal in that catalog relation.
        column: ColumnNumber,
    },
    /// Derived (`ColumnOrigin::Made`) or non-text/other column.
    Other,
}

/// Maps a projected tree column ordinal to its physical native column ordinal.
#[must_use = "Use the physical column ordinal to check native tree column identity."]
pub(crate) fn physical_column(
    columns: &[ColumnNumber],
    column: ColumnNumber,
) -> Option<ColumnNumber> {
    if columns.is_empty() {
        return Some(column);
    }
    let idx = usize::try_from(u32::from(column)).ok()?;
    columns.get(idx).copied()
}

/// Reads the cell kind of `column` from `source`'s input shape rather than the consumer's output shape.
#[must_use = "Use the input column's CellKind to classify path versus text tests."]
pub(crate) fn input_column_kind<Cat>(
    plan: &PreparedProgram,
    source: &BoundSource,
    column: ColumnNumber,
    catalog: &Cat,
) -> Option<CellKind>
where
    Cat: Catalog,
{
    let idx = usize::try_from(u32::from(column)).ok()?;
    match source {
        BoundSource::Node(upstream) => {
            let cols = ryo_table::table::service::columns(ryo_operators::prepare::service::shape(
                plan, *upstream,
            ));
            cols.get(idx).map(|col| col.kind)
        }
        BoundSource::Catalog { relation, .. } => catalog.kinds(*relation).get(idx).copied(),
        BoundSource::Tree {
            relation, columns, ..
        } => {
            let phys = physical_column(columns, column)?;
            let phys_idx = usize::try_from(u32::from(phys)).ok()?;
            catalog.kinds(*relation).get(phys_idx).copied()
        }
        BoundSource::Other => None,
    }
}

/// Traces `(input, column)` of `node` through `ColumnOrigin` to prove source-text or fact origin.
#[must_use = "Inspect ColumnProvenance before attaching text or fact witnesses."]
pub(crate) fn trace_column_provenance<Cat>(
    plan: &PreparedProgram,
    mut node: PlanNodeId,
    mut input: InputNumber,
    mut column: ColumnNumber,
    offers: &FxHashMap<Relation, TargetOffer>,
    catalog: &Cat,
) -> ColumnProvenance
where
    Cat: Catalog,
{
    let mut visited = FxHashSet::default();
    while visited.insert((node, input, column)) {
        let sources = ryo_operators::prepare::service::sources(plan, node);
        match sources.get(usize::from(input)) {
            Some(BoundSource::Tree {
                relation,
                form: TreeForm::Elements,
                columns,
                ..
            }) => {
                let expands = offers
                    .get(relation)
                    .map_or(Expansions::Included, |item| item.expands);
                let own_tree =
                    catalog.covers_own_tree_for(*relation, expands) == TreeCoverage::OwnTree;
                if own_tree
                    && physical_column(columns, column)
                        == Some(ColumnNumber::from(TREE_TEXT_COLUMN))
                {
                    return ColumnProvenance::SourceText;
                }
                return ColumnProvenance::Other;
            }
            Some(BoundSource::Catalog { relation, .. }) => {
                return ColumnProvenance::FactColumn {
                    relation: *relation,
                    column,
                };
            }
            Some(BoundSource::Node(upstream)) => {
                let up_summary = ryo_operators::prepare::service::summary(plan, *upstream);
                let Ok(col_idx) = usize::try_from(u32::from(column)) else {
                    return ColumnProvenance::Other;
                };
                match up_summary.columns.get(col_idx) {
                    Some(ColumnOrigin::Input {
                        input: up_in,
                        column: up_col,
                    }) => {
                        node = *upstream;
                        input = *up_in;
                        column = *up_col;
                    }
                    Some(ColumnOrigin::Made) | None => return ColumnProvenance::Other,
                }
            }
            Some(
                BoundSource::Tree {
                    form: TreeForm::Edges | TreeForm::Places | TreeForm::TokenLinks,
                    ..
                }
                | BoundSource::Other,
            )
            | None => return ColumnProvenance::Other,
        }
    }
    ColumnProvenance::Other
}

/// Intermediate exact-row provenance for one prepared node.
#[derive(Clone, Debug)]
pub(crate) struct ExactRowState {
    /// Node domain equal to this step's exact anchor positions.
    pub nodes: DomainId,
    /// Optional exclusion guard that must fail for this exact set to hold.
    pub guard: NeedId,
    /// Per-column location provenance in output column order.
    pub columns: Box<[ExactColumn]>,
    /// Whether any non-location column is still present in the row.
    pub derivation: RowDerivation,
}

/// Maps a table `CellKind` to its [`ExactField`] when unambiguous.
#[must_use = "Inspect the ExactField to classify an output column for exact certification."]
pub(crate) fn field_from_kind(kind: CellKind) -> ExactField {
    match kind {
        CellKind::File => ExactField::Location(LocationColumn::File),
        CellKind::Node => ExactField::Location(LocationColumn::Node),
        CellKind::Span => ExactField::Location(LocationColumn::Span),
        CellKind::Symbol | CellKind::Number | CellKind::Flag => ExactField::Other,
    }
}

/// Derives an initial [`ExactRowState`] for a direct tree or exact-fact base source.
#[must_use = "Attach the exact row state to the node's proof table when eligible."]
pub(crate) fn base_exact_row(
    source: &BoundSource,
    shape: &Shape,
    node_domain: DomainId,
    program: &WitnessProgram,
) -> Option<ExactRowState> {
    match source {
        BoundSource::Tree { form, .. } => {
            if !matches!(
                form,
                TreeForm::Elements | TreeForm::Places | TreeForm::Edges
            ) {
                return None;
            }
            let shape_cols = ryo_table::table::service::columns(shape);
            let mut cols = Vec::with_capacity(shape_cols.len());
            let mut derivation = RowDerivation::Pure;
            let mut node_seen = false;
            for shape_col in shape_cols {
                let field = field_from_kind(shape_col.kind);
                let depth = if matches!(form, TreeForm::Edges)
                    && field == ExactField::Location(LocationColumn::Node)
                    && !node_seen
                {
                    node_seen = true;
                    TreeDepth(1_u8)
                } else {
                    TreeDepth(0_u8)
                };
                if field == ExactField::Other {
                    derivation = RowDerivation::HasDerived;
                }
                cols.push(ExactColumn { depth, field });
            }
            Some(ExactRowState {
                nodes: node_domain,
                guard: NEED_EMPTY,
                columns: cols.into_boxed_slice(),
                derivation,
            })
        }
        BoundSource::Catalog { relation, .. } => {
            let fact = program
                .as_ref()
                .facts
                .iter()
                .find(|entry| entry.relation == *relation)?;
            if fact.exact != ExactEligibility::Eligible {
                return None;
            }
            let shape_cols = ryo_table::table::service::columns(shape);
            let mut cols = Vec::with_capacity(shape_cols.len());
            let mut derivation = RowDerivation::Pure;
            for shape_col in shape_cols {
                let field = field_from_kind(shape_col.kind);
                if field == ExactField::Other {
                    derivation = RowDerivation::HasDerived;
                }
                cols.push(ExactColumn {
                    depth: TreeDepth(0_u8),
                    field,
                });
            }
            Some(ExactRowState {
                nodes: node_domain,
                guard: NEED_EMPTY,
                columns: cols.into_boxed_slice(),
                derivation,
            })
        }
        BoundSource::Node(_) | BoundSource::Other => None,
    }
}

/// Returns true only for single-input identity-preserving steps allowed to propagate exact rows.
fn is_identity_preserving_step(plan: &PreparedProgram, node: PlanNodeId) -> bool {
    let call = ryo_operators::prepare::service::call(plan, node);
    match OperatorCatalogService::new(Off).name(call) {
        OperatorName::Project | OperatorName::Order | OperatorName::Extend => true,
        OperatorName::Antijoin
        | OperatorName::AsOf
        | OperatorName::Axis
        | OperatorName::Base
        | OperatorName::Capture
        | OperatorName::Closure
        | OperatorName::Cycles
        | OperatorName::Difference
        | OperatorName::FitsRendered
        | OperatorName::Follow
        | OperatorName::GroupCount
        | OperatorName::GroupDigest
        | OperatorName::GroupMax
        | OperatorName::GroupMin
        | OperatorName::GroupOrdinal
        | OperatorName::Intersection
        | OperatorName::Join
        | OperatorName::OrderedDfs
        | OperatorName::OrderedMatch
        | OperatorName::Prefixes
        | OperatorName::Rank
        | OperatorName::RenderSyntax
        | OperatorName::Replace
        | OperatorName::Rows
        | OperatorName::Select
        | OperatorName::SourceMatches
        | OperatorName::SpanBetween
        | OperatorName::SpanBounds
        | OperatorName::SubtreeClass
        | OperatorName::Union
        | OperatorName::Words
        | OperatorName::Worklist => false,
    }
}

/// Propagates exact row provenance across one identity-preserving prepared step.
#[must_use = "Store the propagated exact row when the step preserves exact node identity."]
pub(crate) fn propagate_exact_row(
    plan: &PreparedProgram,
    node: PlanNodeId,
    node_domain: DomainId,
    input_rows: &[Option<ExactRowState>],
) -> Option<ExactRowState> {
    if !is_identity_preserving_step(plan, node)
        || input_rows.len() != 1_usize
        || ryo_operators::prepare::service::sources(plan, node).len() != 1_usize
    {
        return None;
    }
    let summary = ryo_operators::prepare::service::summary(plan, node);
    if !matches!(summary.fails, RowFailure::Never) || !summary.tests.is_empty() {
        return None;
    }
    let single_input = match &summary.gate {
        Gate::AllOf(inputs) if inputs.0.len() == 1_usize => inputs.0.first().copied(),
        Gate::AllOf(_) | Gate::AnyOf(_) | Gate::Always => None,
    }?;
    let parent_row = input_rows.get(usize::from(single_input))?.as_ref()?;
    let shape_cols =
        ryo_table::table::service::columns(ryo_operators::prepare::service::shape(plan, node));
    let mut cols = Vec::with_capacity(shape_cols.len());
    let mut derivation = RowDerivation::Pure;
    for col_idx in 0_usize..shape_cols.len() {
        let origin = summary.columns.get(col_idx)?;
        let exact_col = match *origin {
            ColumnOrigin::Input { input, column } if input == single_input => {
                let idx = usize::try_from(u32::from(column)).ok()?;
                *parent_row.columns.get(idx)?
            }
            ColumnOrigin::Input { .. } | ColumnOrigin::Made => ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Other,
            },
        };
        if exact_col.field == ExactField::Other {
            derivation = RowDerivation::HasDerived;
        }
        cols.push(exact_col);
    }
    Some(ExactRowState {
        nodes: node_domain,
        guard: parent_row.guard,
        columns: cols.into_boxed_slice(),
        derivation,
    })
}

/// Finalizes a [`RootCertificate`] if `row` certifies pure depth-zero location columns.
#[must_use = "Attach the RootCertificate to WitnessProgram::exact when proved."]
pub(crate) fn build_certificate(
    program: &WitnessProgram,
    root: RootIndex,
    row: &ExactRowState,
) -> Option<RootCertificate> {
    if row.nodes == DOMAIN_ANY || row.derivation != RowDerivation::Pure {
        return None;
    }
    let mut columns = Vec::with_capacity(row.columns.len());
    let mut has_file = false;
    let mut has_span = false;
    for col in &row.columns {
        if col.depth != TreeDepth(0_u8) {
            return None;
        }
        match col.field {
            ExactField::Location(loc) => {
                if loc == LocationColumn::File {
                    has_file = true;
                } else if loc == LocationColumn::Span {
                    has_span = true;
                } else {
                    // Node column requires no extra flag.
                }
                columns.push(loc);
            }
            ExactField::Other => return None,
        }
    }
    if !has_file || !has_span {
        return None;
    }
    let mut facts: Vec<FactSlot> = Vec::new();
    program.collect_fact_slots(row.nodes, &mut facts);
    Some(RootCertificate {
        root,
        nodes: row.nodes,
        guard: row.guard,
        facts: facts.into_boxed_slice(),
        columns: columns.into_boxed_slice(),
    })
}
