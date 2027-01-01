//! Extraction-clause assembly and source resolution for cross-file queries.

use super::super::types::{
    AnchorKind, BoundRootSelector, DistinctColBinding, ExtractColumnInput, IndexedPrefix,
    LoweredExtractClause, NormalizedRootSelector, PartitionedPayloads, ResolvedCrossFileSource,
    ResolvedCycleSource, ResolvedJoinSides,
};
use super::{canon_expr, clause, clause_validate, fold, graph};
use crate::query_builder::schema::{
    CaptureBinding, ColumnName, CompareEmitFieldSpec, CompareValueExpr, ExtractCellExpr,
    ExtractClauseSpec, ExtractColumnSpec, QueryRelationName,
};
use crate::query_builder::types::{CaptureName, FactExpr, SuppressionPolicy, SuppressionScope};
use crate::select::constants::{
    COL_ANCHOR, COL_DISTINCT, COL_FIELD_PREFIX, COL_FROM, COL_KEY_PREFIX, COL_TO, COL_WITNESS,
};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    DistinctBy, EmitField, EmitValue, KeyPair, MatchKey, MatchKeySide, NodeVar, NodeVarKind,
    PropRef, Selector, VarBinding,
};
use ryo_relations::table::types::Count;

/// Deterministically bind `selector`'s root node without allocating a randomized handle.
fn bind_root_deterministic(mut selector: Selector) -> Result<BoundRootSelector, ArenaLowerError> {
    if selector
        .arena
        .nodes
        .iter()
        .skip(1_usize)
        .any(|node| node.binding == VarBinding::Bound(NodeVar::root()))
    {
        return Err(ArenaLowerError::NonRootNodeRootBindingForbidden);
    }
    let first = selector
        .arena
        .nodes
        .first()
        .ok_or(ArenaLowerError::InvalidArena)?;
    if let VarBinding::Bound(existing) = first.binding {
        return Ok(BoundRootSelector {
            selector,
            var: existing,
        });
    }
    let mut max_scope0: usize = 0_usize;
    let mut root_in_use = Count(0_usize);
    for node in &selector.arena.nodes {
        if let VarBinding::Bound(var) = node.binding
            && let NodeVarKind::Scoped { scope, ordinal } = var.kind
            && scope.0 == 0_usize
        {
            if var == NodeVar::root() {
                root_in_use.0 = 1_usize;
            }
            if ordinal.0 >= max_scope0 {
                max_scope0 = ordinal
                    .0
                    .checked_add(1_usize)
                    .ok_or(ArenaLowerError::BudgetExceeded)?;
            }
        }
    }
    let chosen = if root_in_use.0 == 0_usize {
        NodeVar::root()
    } else {
        NodeVar {
            kind: NodeVarKind::Scoped {
                scope: Count(0_usize),
                ordinal: Count(max_scope0),
            },
        }
    };
    if let Some(root) = selector.arena.nodes.first_mut() {
        root.binding = VarBinding::Bound(chosen);
    }
    if let NodeVarKind::Scoped { ordinal, .. } = chosen.kind
        && selector.arena.next_var.0 <= ordinal.0
    {
        let next = ordinal
            .0
            .checked_add(1_usize)
            .ok_or(ArenaLowerError::BudgetExceeded)?;
        selector.arena.next_var = Count(next);
    }
    Ok(BoundRootSelector {
        selector,
        var: chosen,
    })
}

/// Partition `payloads` once into left-side extraction columns and comparison output fields via streaming iterators.
pub(super) fn partition_payload_fields(
    left_alias: &CaptureName,
    payloads: Vec<EmitField>,
) -> PartitionedPayloads {
    let cap = payloads.len();
    let mut left_idx = 0_usize;
    payloads.into_iter().fold(
        PartitionedPayloads {
            extract_cols: Vec::with_capacity(cap),
            compare_fields: Vec::with_capacity(cap),
        },
        |mut acc, field| {
            let idx = Count(left_idx);
            left_idx += 1_usize;
            let source = match field.value {
                EmitValue::Prop(prop) => MatchKeySide::Prop(prop),
                EmitValue::Expr(expr) => MatchKeySide::Expr(expr),
            };
            acc.extract_cols.push(ExtractColumnInput {
                name: graph::indexed_column(IndexedPrefix(COL_FIELD_PREFIX), idx),
                source,
            });
            acc.compare_fields.push(CompareEmitFieldSpec {
                name: field.name,
                expr: CompareValueExpr::Column {
                    alias: CaptureName::from(left_alias.as_ref()),
                    column: graph::indexed_column(IndexedPrefix(COL_FIELD_PREFIX), idx),
                },
            });
            acc
        },
    )
}

/// Extract one owned AST/file/line `Selector` into a named relation with `_anchor`, key, distinct, and payload columns.
pub(super) fn build_extract_clause(
    selector: Selector,
    relation: QueryRelationName,
    mut cols: Vec<ExtractColumnInput>,
    suppression: SuppressionPolicy,
) -> Result<LoweredExtractClause, ArenaLowerError> {
    clause_validate::validate_selector_clause(&selector)?;
    let initial_col_captures: Vec<CaptureName> = cols
        .iter()
        .flat_map(|col| match &col.source {
            MatchKeySide::Prop(prop) => vec![graph::format_var_capture(prop.var)],
            MatchKeySide::Expr(expr) => fold::collect_expr_captures(&expr.inner)
                .into_iter()
                .cloned()
                .collect(),
        })
        .collect();
    let NormalizedRootSelector {
        selector,
        suppression,
    } = clause_validate::normalize_root_var_references(
        selector,
        suppression,
        initial_col_captures.as_slice(),
    )?;
    if let Some(root) = selector.arena.nodes.first()
        && let VarBinding::Bound(root_var) = root.binding
        && root_var != NodeVar::root()
    {
        let replacement = graph::format_var_capture(root_var);
        cols = cols
            .into_iter()
            .map(|mut col| {
                col.source = match col.source {
                    MatchKeySide::Prop(mut prop) => {
                        if prop.var == NodeVar::root() {
                            prop.var = root_var;
                        }
                        MatchKeySide::Prop(prop)
                    }
                    MatchKeySide::Expr(mut expr) => {
                        expr.inner = canon_expr::rewrite_fact_expr_root(expr.inner, &replacement)?;
                        MatchKeySide::Expr(expr)
                    }
                };
                Ok(col)
            })
            .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    }
    let mut extra_captures: Vec<CaptureName> = cols
        .iter()
        .flat_map(|col| match &col.source {
            MatchKeySide::Prop(prop) => vec![graph::format_var_capture(prop.var)],
            MatchKeySide::Expr(expr) => fold::collect_expr_captures(&expr.inner)
                .into_iter()
                .cloned()
                .collect(),
        })
        .collect();
    if let SuppressionPolicy::Scoped {
        scope: SuppressionScope::Binding(cap),
        ..
    } = &suppression
    {
        extra_captures.push(cap.clone());
    }
    let lowered =
        clause::lower_normalized_selector_clause(selector, suppression, extra_captures.as_slice())?;
    let extent = clause::emit_target_to_extent(&lowered.emit_target);
    let anchor_kind = AnchorKind::Span;
    let anchor_col = ExtractColumnSpec {
        name: ColumnName::from(COL_ANCHOR),
        expr: ExtractCellExpr::EmittedSpan,
    };
    let witness_col = ExtractColumnSpec {
        name: ColumnName::from(COL_WITNESS),
        expr: ExtractCellExpr::WitnessIdentity,
    };
    let columns: Vec<ExtractColumnSpec> = [anchor_col, witness_col]
        .into_iter()
        .chain(cols.into_iter().map(|col| {
            let expr = match col.source {
                MatchKeySide::Prop(prop) => ExtractCellExpr::Scalar(FactExpr::Read(
                    graph::format_var_capture(prop.var),
                    prop.property.into_fact(),
                )),
                MatchKeySide::Expr(scalar) => ExtractCellExpr::Scalar(scalar.inner),
            };
            ExtractColumnSpec {
                name: col.name,
                expr,
            }
        }))
        .collect();
    Ok(LoweredExtractClause {
        spec: ExtractClauseSpec {
            clause: lowered.clause,
            primary: CaptureBinding::Named(lowered.primary),
            extent,
            relation,
            columns,
            suppression: lowered.suppression,
        },
        anchor_kind,
    })
}

/// Resolve one cross-file or group side into an extraction clause and key column bindings.
pub(super) fn resolve_cross_source(
    selector: Selector,
    keys: Vec<MatchKeySide>,
    distinct: DistinctBy,
    extracted_rel: QueryRelationName,
    payload_extracts: Vec<ExtractColumnInput>,
    suppression: SuppressionPolicy,
) -> Result<ResolvedCrossFileSource, ArenaLowerError> {
    if keys.is_empty() {
        return Err(ArenaLowerError::EmptyJoinKeys);
    }
    let key_len = keys.len();
    let mut extract_cols: Vec<ExtractColumnInput> = keys
        .into_iter()
        .enumerate()
        .map(|(idx, key)| ExtractColumnInput {
            name: graph::indexed_column(IndexedPrefix(COL_KEY_PREFIX), Count(idx)),
            source: key,
        })
        .collect();
    let key_cols: Vec<ColumnName> = (0_usize..key_len)
        .map(|idx| graph::indexed_column(IndexedPrefix(COL_KEY_PREFIX), Count(idx)))
        .collect();
    let distinct_col = match distinct {
        DistinctBy::AllRows => DistinctColBinding::AllRows,
        DistinctBy::By(side) => {
            extract_cols.push(ExtractColumnInput {
                name: ColumnName::from(COL_DISTINCT),
                source: side,
            });
            DistinctColBinding::Column(ColumnName::from(COL_DISTINCT))
        }
    };
    extract_cols.extend(payload_extracts);
    let lowered = build_extract_clause(selector, extracted_rel.clone(), extract_cols, suppression)?;
    Ok(ResolvedCrossFileSource {
        relation: extracted_rel,
        key_cols,
        distinct_col,
        anchor_col: ColumnName::from(COL_ANCHOR),
        anchor_kind: lowered.anchor_kind,
        extract: Box::new(lowered.spec),
    })
}

/// Resolve a `CrossOperation::Cycles` or `ReachableCount` edge source into an extraction clause.
pub(super) fn resolve_cycle_source(
    edges: Selector,
    from: MatchKeySide,
    to: MatchKeySide,
    extracted_rel: QueryRelationName,
    payload_extracts: Vec<ExtractColumnInput>,
    suppression: SuppressionPolicy,
) -> Result<ResolvedCycleSource, ArenaLowerError> {
    let mut extract_cols = Vec::with_capacity(2_usize + payload_extracts.len());
    extract_cols.push(ExtractColumnInput {
        name: ColumnName::from(COL_FROM),
        source: from,
    });
    extract_cols.push(ExtractColumnInput {
        name: ColumnName::from(COL_TO),
        source: to,
    });
    extract_cols.extend(payload_extracts);
    let lowered = build_extract_clause(edges, extracted_rel.clone(), extract_cols, suppression)?;
    Ok(ResolvedCycleSource {
        relation: extracted_rel,
        from_col: ColumnName::from(COL_FROM),
        to_col: ColumnName::from(COL_TO),
        anchor_col: ColumnName::from(COL_ANCHOR),
        anchor_kind: lowered.anchor_kind,
        extract: Box::new(lowered.spec),
    })
}

/// Resolve left and right join key pairs for a `MatchKey`, binding roots explicitly for `SameRootProp`.
pub(super) fn resolve_join_sides(
    left: Selector,
    right: Selector,
    on: MatchKey,
) -> Result<ResolvedJoinSides, ArenaLowerError> {
    match on {
        MatchKey::SameRootProp(property) => {
            let BoundRootSelector {
                selector: left_sel,
                var: left_root,
            } = bind_root_deterministic(left)?;
            let BoundRootSelector {
                selector: right_sel,
                var: right_root,
            } = bind_root_deterministic(right)?;
            Ok(ResolvedJoinSides {
                left_sel,
                right_sel,
                pairs: vec![KeyPair {
                    left: MatchKeySide::Prop(PropRef {
                        var: left_root,
                        property,
                    }),
                    right: MatchKeySide::Prop(PropRef {
                        var: right_root,
                        property,
                    }),
                }],
            })
        }
        MatchKey::Pair {
            left: l_ref,
            right: r_ref,
        } => Ok(ResolvedJoinSides {
            left_sel: left,
            right_sel: right,
            pairs: vec![KeyPair {
                left: MatchKeySide::Prop(l_ref),
                right: MatchKeySide::Prop(r_ref),
            }],
        }),
        MatchKey::Sides {
            left: left_key,
            right: right_key,
        } => Ok(ResolvedJoinSides {
            left_sel: left,
            right_sel: right,
            pairs: vec![KeyPair {
                left: left_key,
                right: right_key,
            }],
        }),
        MatchKey::Many(pairs) => {
            if pairs.is_empty() {
                return Err(ArenaLowerError::EmptyJoinKeys);
            }
            Ok(ResolvedJoinSides {
                left_sel: left,
                right_sel: right,
                pairs,
            })
        }
    }
}
