//! Lowering of cross-file joins, anti-joins, grouping queries, cycle detection, and mixed multi-file query builders.

use super::super::types::{
    AnchorKind, CompareArmEntry, CrossFileArmOutput, DistinctColBinding, IndexedPrefix,
    LoweredStageTwo, PartitionedPayloads, ReachThresholdSpec, ResolvedJoinSides, ScopedRelPrefix,
    WiredStageTwo,
};
use super::{canon, clause, clause_validate, dir_companion, extract, graph};
use crate::query_builder::schema::{
    ColumnName, CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec, CompareEmitAnchorSpec,
    ComparePredSpec, CompareValueExpr, CompareWitnessSpec, MatchQueryStage, MultiQuerySpec,
    QuerySpec,
};
use crate::query_builder::types::{
    CaptureName, FactComparison, IntLiteral, OrderComparison, SelectorLanguage, SetMembership,
    SuppressionPolicy,
};
use crate::select::constants::{
    ALIAS_A, ALIAS_B, ALIAS_EDGE, ALIAS_EXCL_PREFIX, COL_ANCHOR, COL_WITNESS, REL_EDGES_PREFIX,
    REL_EXCL_PREFIX, REL_GROUP_PREFIX, REL_LEFT_PREFIX, REL_REACH_PREFIX, REL_RIGHT_PREFIX,
    REL_SINGLE_PREFIX,
};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    Arm, CountPred, CountSelector, CrossOperation, CrossSelector, DistinctBy, Query, RuleScope,
    Selector,
};
use rustc_hash::FxHashSet;
use ryo_relations::table::types::Count;
use std::mem;

/// Translate `CountPred` into an ordering comparison and signed integer threshold.
fn count_pred_to_threshold(pred: CountPred) -> ReachThresholdSpec {
    let (comparison, raw) = match pred {
        CountPred::Eq(n) => (OrderComparison::Equal, n.0),
        CountPred::Not(n) => (OrderComparison::Unequal, n.0),
        CountPred::Gt(n) => (OrderComparison::Greater, n.0),
        CountPred::Ge(n) => (OrderComparison::AtLeast, n.0),
        CountPred::Lt(n) => (OrderComparison::Less, n.0),
        CountPred::Le(n) => (OrderComparison::AtMost, n.0),
    };
    let rhs = match i64::try_from(raw) {
        Ok(val) => IntLiteral::from(val),
        Err(_) => IntLiteral::from(i64::MAX),
    };
    ReachThresholdSpec { comparison, rhs }
}

/// Conjoin `addition` onto `base`, collapsing `ComparePredSpec::True` directly.
fn conjoin_pred(base: ComparePredSpec, addition: ComparePredSpec) -> ComparePredSpec {
    match base {
        ComparePredSpec::True => addition,
        existing @ (ComparePredSpec::And(..)
        | ComparePredSpec::Or(..)
        | ComparePredSpec::Compare { .. }
        | ComparePredSpec::NotExists { .. }
        | ComparePredSpec::Exists { .. }
        | ComparePredSpec::Count { .. }
        | ComparePredSpec::Cyclic { .. }
        | ComparePredSpec::ReachableCount { .. }) => {
            ComparePredSpec::And(Box::new(existing), Box::new(addition))
        }
    }
}

/// Lower one single-file `Selector` carrying `payload_fields` into a 1-binding extract + compare arm.
fn lower_single_with_fields_arm(
    mut selector: Selector,
    fallback_suppression: &SuppressionPolicy,
    query_scope: RuleScope,
    arm_index: Count,
) -> Result<CrossFileArmOutput, ArenaLowerError> {
    let digest = graph::digest_of(&selector);
    let extracted_rel = graph::scoped_relation_name(
        query_scope,
        arm_index,
        ScopedRelPrefix(REL_SINGLE_PREFIX),
        digest,
    );
    let payloads = mem::take(&mut selector.payload_fields);
    let left_alias = CaptureName::from(ALIAS_A);
    let PartitionedPayloads {
        extract_cols,
        compare_fields,
    } = extract::partition_payload_fields(&left_alias, payloads);
    let arm_suppress = mem::replace(&mut selector.suppression, SuppressionPolicy::None);
    let suppression = clause::resolve_suppression(arm_suppress, fallback_suppression);
    let language = selector.language.clone();
    let lowered =
        extract::build_extract_clause(selector, extracted_rel.clone(), extract_cols, suppression)?;
    let compare = CompareClauseSpec {
        compare_bindings: vec![CompareBindingSpec {
            alias: left_alias.clone(),
            relation: extracted_rel,
        }],
        compare_predicate: ComparePredSpec::True,
        compare_anchor: CompareEmitAnchorSpec {
            alias: left_alias.clone(),
            column: ColumnName::from(COL_ANCHOR),
        },
        compare_witness: CompareWitnessSpec::Column {
            alias: left_alias,
            column: ColumnName::from(COL_WITNESS),
        },
        compare_fields,
    };
    Ok(CrossFileArmOutput {
        extracts: vec![lowered.spec],
        compare,
        anchor_kind: lowered.anchor_kind,
        language,
    })
}

/// Resolve the effective `RuleScope`, preferring an explicit arm ordinal over the enclosing query scope.
const fn effective_scope(arm_scope: RuleScope, query_scope: RuleScope) -> RuleScope {
    match arm_scope {
        RuleScope::Ordinal(ord) => RuleScope::Ordinal(ord),
        RuleScope::ContentHash => query_scope,
    }
}

/// Build the conjunction of equi-join comparisons aligning `left_cols` with `right_cols`.
fn build_equi_join_predicate(
    left_alias: CaptureName,
    left_cols: &[ColumnName],
    right_alias: CaptureName,
    right_cols: &[ColumnName],
) -> Result<ComparePredSpec, ArenaLowerError> {
    if left_cols.is_empty() || left_cols.len() != right_cols.len() {
        return Err(ArenaLowerError::EmptyJoinKeys);
    }
    let mut pairs = left_cols.iter().zip(right_cols.iter());
    let Some((first_l, first_r)) = pairs.next() else {
        return Err(ArenaLowerError::EmptyJoinKeys);
    };
    let seed = ComparePredSpec::Compare {
        left: CompareValueExpr::Column {
            alias: left_alias.clone(),
            column: ColumnName::from(first_l.as_ref()),
        },
        comparison: FactComparison::Equal,
        right: CompareValueExpr::Column {
            alias: right_alias.clone(),
            column: ColumnName::from(first_r.as_ref()),
        },
    };
    Ok(pairs.fold(seed, |acc, (l_col, r_col)| {
        ComparePredSpec::And(
            Box::new(acc),
            Box::new(ComparePredSpec::Compare {
                left: CompareValueExpr::Column {
                    alias: left_alias.clone(),
                    column: ColumnName::from(l_col.as_ref()),
                },
                comparison: FactComparison::Equal,
                right: CompareValueExpr::Column {
                    alias: right_alias.clone(),
                    column: ColumnName::from(r_col.as_ref()),
                },
            }),
        )
    }))
}

/// Lower one `CountSelector` arm with inherited suppression, scope, and arm index.
fn lower_group_arm(
    mut group: CountSelector,
    fallback_suppression: &SuppressionPolicy,
    query_scope: RuleScope,
    arm_index: Count,
) -> Result<CrossFileArmOutput, ArenaLowerError> {
    let digest = graph::digest_of(&group);
    let scope = effective_scope(group.scope, query_scope);
    let extracted_rel =
        graph::scoped_relation_name(scope, arm_index, ScopedRelPrefix(REL_GROUP_PREFIX), digest);
    let mut payloads = mem::take(&mut group.source.payload_fields);
    payloads.extend(group.payload_fields);
    let left_alias = CaptureName::from(ALIAS_A);
    let PartitionedPayloads {
        extract_cols,
        compare_fields,
    } = extract::partition_payload_fields(&left_alias, payloads);
    let src_suppress = mem::replace(&mut group.source.suppression, SuppressionPolicy::None);
    let arm_suppress = clause::resolve_suppression(group.suppression, fallback_suppression);
    let suppression = clause::resolve_suppression(src_suppress, &arm_suppress);
    let language = group.source.language.clone();
    let resolved = extract::resolve_cross_source(
        group.source,
        group.keys,
        group.distinct,
        extracted_rel,
        extract_cols,
        suppression,
    )?;
    let distinct = match resolved.distinct_col {
        DistinctColBinding::AllRows => CompareDistinctSpec::AllRows,
        DistinctColBinding::Column(col) => CompareDistinctSpec::DistinctColumn(col),
    };
    let join_pred = build_equi_join_predicate(
        left_alias.clone(),
        resolved.key_cols.as_slice(),
        CaptureName::from(ALIAS_B),
        resolved.key_cols.as_slice(),
    )?;
    let compare = CompareClauseSpec {
        compare_bindings: vec![CompareBindingSpec {
            alias: left_alias.clone(),
            relation: resolved.relation.clone(),
        }],
        compare_predicate: ComparePredSpec::Count {
            binding: CompareBindingSpec {
                alias: CaptureName::from(ALIAS_B),
                relation: resolved.relation,
            },
            distinct,
            predicate: Box::new(join_pred),
            comparison: group.comparison,
            rhs: CompareValueExpr::Number(group.threshold),
        },
        compare_anchor: CompareEmitAnchorSpec {
            alias: left_alias.clone(),
            column: resolved.anchor_col,
        },
        compare_witness: CompareWitnessSpec::Column {
            alias: left_alias,
            column: ColumnName::from(COL_WITNESS),
        },
        compare_fields,
    };
    Ok(CrossFileArmOutput {
        extracts: vec![*resolved.extract],
        compare,
        anchor_kind: resolved.anchor_kind,
        language,
    })
}

/// Lower one `CrossSelector` arm with inherited suppression, scope, and arm index.
fn lower_cross_arm(
    cross: CrossSelector,
    fallback_suppression: &SuppressionPolicy,
    query_scope: RuleScope,
    arm_index: Count,
) -> Result<CrossFileArmOutput, ArenaLowerError> {
    let digest = graph::digest_of(&cross);
    let scope = effective_scope(cross.scope, query_scope);
    let arm_suppress = clause::resolve_suppression(cross.suppression, fallback_suppression);
    match cross.operation {
        CrossOperation::Matching { left, right, on } => {
            let ResolvedJoinSides {
                mut left_sel,
                mut right_sel,
                pairs,
            } = extract::resolve_join_sides(left, right, on)?;
            let mut left_keys = Vec::with_capacity(pairs.len());
            let mut right_keys = Vec::with_capacity(pairs.len());
            for pair in pairs {
                left_keys.push(pair.left);
                right_keys.push(pair.right);
            }
            let mut payloads = mem::take(&mut left_sel.payload_fields);
            payloads.extend(cross.payload_fields);
            let left_alias = CaptureName::from(ALIAS_A);
            let right_alias = CaptureName::from(ALIAS_B);
            let PartitionedPayloads {
                extract_cols,
                compare_fields,
            } = extract::partition_payload_fields(&left_alias, payloads);
            let left_suppress = clause::resolve_suppression(
                mem::replace(&mut left_sel.suppression, SuppressionPolicy::None),
                &arm_suppress,
            );
            let right_suppress = mem::replace(&mut right_sel.suppression, SuppressionPolicy::None);
            let left_rel = graph::scoped_relation_name(
                scope,
                arm_index,
                ScopedRelPrefix(REL_LEFT_PREFIX),
                digest,
            );
            let right_rel = graph::scoped_relation_name(
                scope,
                arm_index,
                ScopedRelPrefix(REL_RIGHT_PREFIX),
                digest,
            );
            let language = left_sel.language.clone();
            let left_src = extract::resolve_cross_source(
                left_sel,
                left_keys,
                DistinctBy::AllRows,
                left_rel,
                extract_cols,
                left_suppress,
            )?;
            let right_src = extract::resolve_cross_source(
                right_sel,
                right_keys,
                DistinctBy::AllRows,
                right_rel,
                Vec::new(),
                right_suppress,
            )?;
            let join_pred = build_equi_join_predicate(
                left_alias.clone(),
                left_src.key_cols.as_slice(),
                right_alias.clone(),
                right_src.key_cols.as_slice(),
            )?;
            let compare = CompareClauseSpec {
                compare_bindings: vec![
                    CompareBindingSpec {
                        alias: left_alias.clone(),
                        relation: left_src.relation,
                    },
                    CompareBindingSpec {
                        alias: right_alias,
                        relation: right_src.relation,
                    },
                ],
                compare_predicate: join_pred,
                compare_anchor: CompareEmitAnchorSpec {
                    alias: left_alias.clone(),
                    column: left_src.anchor_col,
                },
                compare_witness: CompareWitnessSpec::Column {
                    alias: left_alias,
                    column: ColumnName::from(COL_WITNESS),
                },
                compare_fields,
            };
            Ok(CrossFileArmOutput {
                extracts: vec![*left_src.extract, *right_src.extract],
                compare,
                anchor_kind: left_src.anchor_kind,
                language,
            })
        }
        CrossOperation::Without { left, right, on } => {
            let ResolvedJoinSides {
                mut left_sel,
                mut right_sel,
                pairs,
            } = extract::resolve_join_sides(left, right, on)?;
            let mut left_keys = Vec::with_capacity(pairs.len());
            let mut right_keys = Vec::with_capacity(pairs.len());
            for pair in pairs {
                left_keys.push(pair.left);
                right_keys.push(pair.right);
            }
            let mut payloads = mem::take(&mut left_sel.payload_fields);
            payloads.extend(cross.payload_fields);
            let left_alias = CaptureName::from(ALIAS_A);
            let PartitionedPayloads {
                extract_cols,
                compare_fields,
            } = extract::partition_payload_fields(&left_alias, payloads);
            let left_suppress = clause::resolve_suppression(
                mem::replace(&mut left_sel.suppression, SuppressionPolicy::None),
                &arm_suppress,
            );
            let right_suppress = mem::replace(&mut right_sel.suppression, SuppressionPolicy::None);
            let left_rel = graph::scoped_relation_name(
                scope,
                arm_index,
                ScopedRelPrefix(REL_LEFT_PREFIX),
                digest,
            );
            let right_rel = graph::scoped_relation_name(
                scope,
                arm_index,
                ScopedRelPrefix(REL_RIGHT_PREFIX),
                digest,
            );
            let language = left_sel.language.clone();
            let left_src = extract::resolve_cross_source(
                left_sel,
                left_keys,
                DistinctBy::AllRows,
                left_rel,
                extract_cols,
                left_suppress,
            )?;
            let right_src = extract::resolve_cross_source(
                right_sel,
                right_keys,
                DistinctBy::AllRows,
                right_rel,
                Vec::new(),
                right_suppress,
            )?;
            let join_pred = build_equi_join_predicate(
                left_alias.clone(),
                left_src.key_cols.as_slice(),
                CaptureName::from(ALIAS_B),
                right_src.key_cols.as_slice(),
            )?;
            let compare = CompareClauseSpec {
                compare_bindings: vec![CompareBindingSpec {
                    alias: left_alias.clone(),
                    relation: left_src.relation,
                }],
                compare_predicate: ComparePredSpec::NotExists {
                    binding: CompareBindingSpec {
                        alias: CaptureName::from(ALIAS_B),
                        relation: right_src.relation,
                    },
                    predicate: Box::new(join_pred),
                },
                compare_anchor: CompareEmitAnchorSpec {
                    alias: left_alias.clone(),
                    column: left_src.anchor_col,
                },
                compare_witness: CompareWitnessSpec::Column {
                    alias: left_alias,
                    column: ColumnName::from(COL_WITNESS),
                },
                compare_fields,
            };
            Ok(CrossFileArmOutput {
                extracts: vec![*left_src.extract, *right_src.extract],
                compare,
                anchor_kind: left_src.anchor_kind,
                language,
            })
        }
        CrossOperation::Cycles {
            mut edges,
            from,
            to,
        } => {
            let mut payloads = mem::take(&mut edges.payload_fields);
            payloads.extend(cross.payload_fields);
            let edge_alias = CaptureName::from(ALIAS_EDGE);
            let PartitionedPayloads {
                extract_cols,
                compare_fields,
            } = extract::partition_payload_fields(&edge_alias, payloads);
            let edge_suppress = clause::resolve_suppression(
                mem::replace(&mut edges.suppression, SuppressionPolicy::None),
                &arm_suppress,
            );
            let edges_rel = graph::scoped_relation_name(
                scope,
                arm_index,
                ScopedRelPrefix(REL_EDGES_PREFIX),
                digest,
            );
            let language = edges.language.clone();
            let src = extract::resolve_cycle_source(
                edges,
                from,
                to,
                edges_rel,
                extract_cols,
                edge_suppress,
            )?;
            let compare = CompareClauseSpec {
                compare_bindings: vec![CompareBindingSpec {
                    alias: edge_alias.clone(),
                    relation: src.relation.clone(),
                }],
                compare_predicate: ComparePredSpec::Cyclic {
                    edge_relation: src.relation,
                    src_column: src.from_col.clone(),
                    dst_column: src.to_col.clone(),
                    from_expr: CompareValueExpr::Column {
                        alias: edge_alias.clone(),
                        column: src.from_col,
                    },
                    to_expr: CompareValueExpr::Column {
                        alias: edge_alias.clone(),
                        column: src.to_col,
                    },
                },
                compare_anchor: CompareEmitAnchorSpec {
                    alias: edge_alias.clone(),
                    column: src.anchor_col,
                },
                compare_witness: CompareWitnessSpec::Column {
                    alias: edge_alias,
                    column: ColumnName::from(COL_WITNESS),
                },
                compare_fields,
            };
            Ok(CrossFileArmOutput {
                extracts: vec![*src.extract],
                compare,
                anchor_kind: src.anchor_kind,
                language,
            })
        }
        CrossOperation::ReachableCount {
            mut edges,
            from,
            to,
            threshold,
        } => {
            let mut payloads = mem::take(&mut edges.payload_fields);
            payloads.extend(cross.payload_fields);
            let edge_alias = CaptureName::from(ALIAS_EDGE);
            let PartitionedPayloads {
                extract_cols,
                compare_fields,
            } = extract::partition_payload_fields(&edge_alias, payloads);
            let edge_suppress = clause::resolve_suppression(
                mem::replace(&mut edges.suppression, SuppressionPolicy::None),
                &arm_suppress,
            );
            let edges_rel = graph::scoped_relation_name(
                scope,
                arm_index,
                ScopedRelPrefix(REL_REACH_PREFIX),
                digest,
            );
            let language = edges.language.clone();
            let src = extract::resolve_cycle_source(
                edges,
                from,
                to,
                edges_rel,
                extract_cols,
                edge_suppress,
            )?;
            let ReachThresholdSpec { comparison, rhs } = count_pred_to_threshold(threshold);
            let compare = CompareClauseSpec {
                compare_bindings: vec![CompareBindingSpec {
                    alias: edge_alias.clone(),
                    relation: src.relation.clone(),
                }],
                compare_predicate: ComparePredSpec::ReachableCount {
                    edge_relation: src.relation,
                    src_column: src.from_col.clone(),
                    dst_column: src.to_col,
                    from_expr: CompareValueExpr::Column {
                        alias: edge_alias.clone(),
                        column: src.from_col,
                    },
                    comparison,
                    rhs: CompareValueExpr::Number(rhs),
                },
                compare_anchor: CompareEmitAnchorSpec {
                    alias: edge_alias.clone(),
                    column: src.anchor_col,
                },
                compare_witness: CompareWitnessSpec::Column {
                    alias: edge_alias,
                    column: ColumnName::from(COL_WITNESS),
                },
                compare_fields,
            };
            Ok(CrossFileArmOutput {
                extracts: vec![*src.extract],
                compare,
                anchor_kind: src.anchor_kind,
                language,
            })
        }
    }
}

/// Return whether two `SelectorLanguage` scopes can match overlapping files.
fn languages_compatible(arm: &SelectorLanguage, excl: &SelectorLanguage) -> SetMembership {
    if arm == excl || *arm == SelectorLanguage::Default || *excl == SelectorLanguage::Default {
        SetMembership::In
    } else {
        SetMembership::NotIn
    }
}

/// Wire Stage-2 `unless` exclusions onto every `CompareClauseSpec` sharing the exclusion's anchor kind and language.
fn apply_stage_two_exclusions(
    mut stage_two: LoweredStageTwo,
    exclusions: Vec<Selector>,
    scope: RuleScope,
) -> Result<WiredStageTwo, ArenaLowerError> {
    clause_validate::check_stage_two_exclusion_budget(&stage_two.compares, &exclusions)?;
    let mut unattached = Vec::new();
    let span_has_default = if stage_two.compares.iter().any(|entry| {
        entry.anchor_kind == AnchorKind::Span && entry.language == SelectorLanguage::Default
    }) {
        SetMembership::In
    } else {
        SetMembership::NotIn
    };
    let span_langs: FxHashSet<SelectorLanguage> = stage_two
        .compares
        .iter()
        .filter(|entry| {
            entry.anchor_kind == AnchorKind::Span && entry.language != SelectorLanguage::Default
        })
        .map(|entry| entry.language.clone())
        .collect();
    exclusions
        .into_iter()
        .enumerate()
        .try_for_each(|(excl_idx, excl)| {
            clause_validate::validate_selector_clause(&excl)?;
            let excl_lang = excl.language.clone();
            let any_compatible = span_has_default == SetMembership::In
                || excl_lang == SelectorLanguage::Default
                || span_langs.get(&excl_lang).is_some();
            if !any_compatible {
                unattached.push(excl);
                return Ok(());
            }
            let digest = graph::digest_of(&excl);
            let excl_rel = graph::scoped_relation_name(
                scope,
                Count(excl_idx),
                ScopedRelPrefix(REL_EXCL_PREFIX),
                digest,
            );
            let lowered = extract::build_extract_clause(
                excl,
                excl_rel.clone(),
                Vec::new(),
                SuppressionPolicy::None,
            )?;
            let alias = graph::indexed_label(IndexedPrefix(ALIAS_EXCL_PREFIX), Count(excl_idx));
            let mut attached = SetMembership::NotIn;
            stage_two
                .compares
                .iter_mut()
                .filter(|entry| {
                    entry.anchor_kind == lowered.anchor_kind
                        && languages_compatible(&entry.language, &excl_lang) == SetMembership::In
                })
                .for_each(|entry| {
                    attached = SetMembership::In;
                    let anchor_eq = ComparePredSpec::Compare {
                        left: CompareValueExpr::Column {
                            alias: alias.clone(),
                            column: ColumnName::from(COL_ANCHOR),
                        },
                        comparison: FactComparison::Equal,
                        right: CompareValueExpr::Column {
                            alias: entry.compare.compare_anchor.alias.clone(),
                            column: entry.compare.compare_anchor.column.clone(),
                        },
                    };
                    let pred = match &entry.compare.compare_witness {
                        CompareWitnessSpec::Absent => anchor_eq,
                        CompareWitnessSpec::Column {
                            alias: target_alias,
                            column: target_col,
                        } => ComparePredSpec::And(
                            Box::new(anchor_eq),
                            Box::new(ComparePredSpec::Compare {
                                left: CompareValueExpr::Column {
                                    alias: alias.clone(),
                                    column: ColumnName::from(COL_WITNESS),
                                },
                                comparison: FactComparison::Equal,
                                right: CompareValueExpr::Column {
                                    alias: target_alias.clone(),
                                    column: target_col.clone(),
                                },
                            }),
                        ),
                    };
                    let not_exists = ComparePredSpec::NotExists {
                        binding: CompareBindingSpec {
                            alias: alias.clone(),
                            relation: excl_rel.clone(),
                        },
                        predicate: Box::new(pred),
                    };
                    let prev =
                        mem::replace(&mut entry.compare.compare_predicate, ComparePredSpec::True);
                    entry.compare.compare_predicate = conjoin_pred(prev, not_exists);
                });
            if attached == SetMembership::In {
                stage_two.extracts.push(lowered.spec);
            }
            Ok(())
        })?;
    Ok(WiredStageTwo {
        stage_two,
        unattached,
    })
}

/// Lower any single-file, directory-companion, group, cross-file, or mixed `Query` into a `MultiQuerySpec`.
pub(super) fn lower_query_multi(builder: Query) -> Result<MultiQuerySpec, ArenaLowerError> {
    let builder = canon::canonicalize_query(builder)?;
    let suppression = builder.suppression;
    let scope = builder.scope;
    let matches = clause_validate::dedup_preserving_order(builder.matches);
    let exclusions = clause_validate::dedup_preserving_order(builder.exclusions);
    let match_cap = matches.len();
    let excl_cap = exclusions.len();
    let multi_named_excls = clause_validate::has_multiple_named_languages(&exclusions);
    let use_stage_two = clause_validate::query_needs_stage_two(&matches, multi_named_excls);
    let mut single_arms = Vec::with_capacity(match_cap + excl_cap);
    let mut has_dir_companion = SetMembership::NotIn;
    let mut stage_two = LoweredStageTwo {
        extracts: Vec::with_capacity(match_cap * 2_usize + excl_cap),
        compares: Vec::with_capacity(match_cap),
    };
    let mut cross_arm_ordinal = 0_usize;
    matches.into_iter().try_for_each(|arm| match arm {
        Arm::Single(selector) => {
            if !selector.dir_has_files.is_empty() || !selector.dir_no_files.is_empty() {
                has_dir_companion = SetMembership::In;
                let compare = dir_companion::lower_dir_companion_compare(*selector, &suppression)?;
                stage_two.compares.push(CompareArmEntry {
                    compare,
                    anchor_kind: AnchorKind::File,
                    language: SelectorLanguage::Default,
                });
            } else if use_stage_two == SetMembership::In {
                let out = lower_single_with_fields_arm(
                    *selector,
                    &suppression,
                    scope,
                    Count(cross_arm_ordinal),
                )?;
                cross_arm_ordinal += 1_usize;
                stage_two.extracts.extend(out.extracts);
                stage_two.compares.push(CompareArmEntry {
                    compare: out.compare,
                    anchor_kind: out.anchor_kind,
                    language: out.language,
                });
            } else {
                single_arms.push(clause::lower_emit_arm(*selector, &suppression)?);
            }
            Ok(())
        }
        Arm::Group(group) => {
            let out = lower_group_arm(*group, &suppression, scope, Count(cross_arm_ordinal))?;
            cross_arm_ordinal += 1_usize;
            stage_two.extracts.extend(out.extracts);
            stage_two.compares.push(CompareArmEntry {
                compare: out.compare,
                anchor_kind: out.anchor_kind,
                language: out.language,
            });
            Ok(())
        }
        Arm::Cross(cross) => {
            let out = lower_cross_arm(*cross, &suppression, scope, Count(cross_arm_ordinal))?;
            cross_arm_ordinal += 1_usize;
            stage_two.extracts.extend(out.extracts);
            stage_two.compares.push(CompareArmEntry {
                compare: out.compare,
                anchor_kind: out.anchor_kind,
                language: out.language,
            });
            Ok(())
        }
    })?;
    if !exclusions.is_empty() {
        if has_dir_companion == SetMembership::In {
            return Err(ArenaLowerError::UnsupportedDirectoryExclusion);
        }
        if !stage_two.compares.is_empty() {
            let wired = apply_stage_two_exclusions(stage_two, exclusions, scope)?;
            stage_two = wired.stage_two;
            wired.unattached.into_iter().try_for_each(|excl| {
                single_arms.push(clause::lower_exclude_arm(excl)?);
                Ok::<(), ArenaLowerError>(())
            })?;
        } else {
            exclusions.into_iter().try_for_each(|excl| {
                single_arms.push(clause::lower_exclude_arm(excl)?);
                Ok::<(), ArenaLowerError>(())
            })?;
        }
    }
    let compares = stage_two
        .compares
        .into_iter()
        .map(|entry| entry.compare)
        .collect();
    let match_query = if single_arms.is_empty() {
        MatchQueryStage::Absent
    } else {
        MatchQueryStage::Present(QuerySpec { arms: single_arms })
    };
    Ok(MultiQuerySpec {
        match_query,
        extracts: stage_two.extracts,
        compares,
    })
}
