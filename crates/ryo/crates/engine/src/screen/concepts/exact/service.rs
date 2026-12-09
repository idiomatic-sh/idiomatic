//! Exact-certificate derivation from prepared step summaries and output shapes.

use super::types::{ExactColumn, ExactField, LocationColumn, RowDerivation, TreeDepth};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, ExactEligibility, FactSlot, NEED_EMPTY, NeedId, RootCertificate,
    RootIndex, WitnessProgram,
};
use ryo_operators::{
    BoundSource, ColumnOrigin, Gate, PlanNodeId, PreparedProgram, RowFailure, TreeForm,
};
use ryo_table::{CellKind, Shape};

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

/// Propagates exact row provenance across one prepared step using `StepSummary`.
#[must_use = "Store the propagated exact row when the step preserves exact node identity."]
pub(crate) fn propagate_exact_row(
    plan: &PreparedProgram,
    node: PlanNodeId,
    node_domain: DomainId,
    input_rows: &[Option<ExactRowState>],
) -> Option<ExactRowState> {
    let summary = ryo_operators::prepare::service::summary(plan, node);
    if !matches!(summary.fails, RowFailure::Never) {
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
    for (col_idx, shape_col) in shape_cols.iter().enumerate() {
        let origin = summary.columns.get(col_idx)?;
        let exact_col = match *origin {
            ColumnOrigin::Input { input, column } if input == single_input => {
                usize::try_from(u32::from(column))
                    .map_or(None, |idx| parent_row.columns.get(idx).copied())
                    .unwrap_or(ExactColumn {
                        depth: TreeDepth(0_u8),
                        field: field_from_kind(shape_col.kind),
                    })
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
