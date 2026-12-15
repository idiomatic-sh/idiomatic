//! Snapshot and validated restore for [`TreePattern`] and its nested condition/probe types.

use super::interface::PrefixPatternSnapshotServicePort;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, AnchorWeight, AxisPatternDir, CheckPolarity, ChildCountIdx, ChildCountSpec,
    ChildOrdinalGuard, ExistentialCheck, FieldCondition, HopOp, NodeCheck, PatternAxisIdx,
    PatternAxisSpec, PatternChildOrdinal, PatternCountLit, PatternGuard, PrefixAtom,
    PrefixCondition, PrefixExpr, PrefixMatcherId, PrefixPredicateId, PrefixReg, ProbeStep,
    TreePattern,
};
use crate::prepare::concepts::prefix_snapshot::types::{
    AnchorPlanSnapshot, AxisIndex, AxisPatternDirSnapshot, BranchWeight, CheckPolaritySnapshot,
    ChildCountIndex, ChildCountSpecSnapshot, ChildOrdinalGuardSnapshot, ExistentialCheckSnapshot,
    FieldConditionSnapshot, HopOpSnapshot, MatcherIndex, NodeCheckFlags, NodeCheckSnapshot,
    OptionalComparator, OptionalSeed, OrdinalValue, PatternAxisSpecSnapshot, PatternDemandSnapshot,
    PatternGuardSnapshot, PatternRegIndex, PredicateIndex, PrefixAtomSnapshot,
    PrefixConditionSnapshot, PrefixExprSnapshot, ProbeStepSnapshot, SignedCount, SnapshotWord,
    TreePatternSnapshot,
};
use crate::prepare::concepts::snapshot::types::PreparedRestoreFault;
use instrumentation::Instruments;
use ryo_table::table::types::Count;

/// Convert an [`AxisPatternDir`] into its snapshot enum.
const fn snap_axis_dir(dir: AxisPatternDir) -> AxisPatternDirSnapshot {
    match dir {
        AxisPatternDir::Parent => AxisPatternDirSnapshot::Parent,
        AxisPatternDir::Child => AxisPatternDirSnapshot::Child,
        AxisPatternDir::Ancestor => AxisPatternDirSnapshot::Ancestor,
        AxisPatternDir::NearestAncestor => AxisPatternDirSnapshot::NearestAncestor,
        AxisPatternDir::NextSibling => AxisPatternDirSnapshot::NextSibling,
        AxisPatternDir::PreviousSibling => AxisPatternDirSnapshot::PreviousSibling,
        AxisPatternDir::Descendant => AxisPatternDirSnapshot::Descendant,
    }
}

/// Convert an [`AxisPatternDirSnapshot`] back to [`AxisPatternDir`].
const fn restore_axis_dir(dir: AxisPatternDirSnapshot) -> AxisPatternDir {
    match dir {
        AxisPatternDirSnapshot::Parent => AxisPatternDir::Parent,
        AxisPatternDirSnapshot::Child => AxisPatternDir::Child,
        AxisPatternDirSnapshot::Ancestor => AxisPatternDir::Ancestor,
        AxisPatternDirSnapshot::NearestAncestor => AxisPatternDir::NearestAncestor,
        AxisPatternDirSnapshot::NextSibling => AxisPatternDir::NextSibling,
        AxisPatternDirSnapshot::PreviousSibling => AxisPatternDir::PreviousSibling,
        AxisPatternDirSnapshot::Descendant => AxisPatternDir::Descendant,
    }
}

/// Convert a [`PrefixAtom`] into its snapshot enum.
fn snap_atom(atom: &PrefixAtom) -> PrefixAtomSnapshot {
    match atom {
        PrefixAtom::Text(id) => PrefixAtomSnapshot::Text(PredicateIndex(id.0)),
        PrefixAtom::NotText(id) => PrefixAtomSnapshot::NotText(PredicateIndex(id.0)),
        PrefixAtom::SpanRegex(id) => PrefixAtomSnapshot::SpanRegex(PredicateIndex(id.0)),
        PrefixAtom::KindEq(word) => PrefixAtomSnapshot::KindEq(SnapshotWord(word.0)),
        PrefixAtom::KindNe(word) => PrefixAtomSnapshot::KindNe(SnapshotWord(word.0)),
        PrefixAtom::KindIn(words) => {
            PrefixAtomSnapshot::KindIn(words.iter().map(|word| SnapshotWord(word.0)).collect())
        }
        PrefixAtom::KindNotIn(words) => {
            PrefixAtomSnapshot::KindNotIn(words.iter().map(|word| SnapshotWord(word.0)).collect())
        }
    }
}

/// Validate a predicate index against `pred_count`.
fn check_pred(
    id: PredicateIndex,
    pred_count: Count,
) -> Result<PrefixPredicateId, PreparedRestoreFault> {
    let idx = usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPrefixIndex)?;
    if idx >= usize::from(pred_count) {
        return Err(PreparedRestoreFault::InvalidPrefixIndex);
    }
    Ok(PrefixPredicateId(id.0))
}

/// Restore and bounds-check a [`PrefixAtomSnapshot`].
fn restore_atom(
    atom: PrefixAtomSnapshot,
    pred_count: Count,
) -> Result<PrefixAtom, PreparedRestoreFault> {
    match atom {
        PrefixAtomSnapshot::Text(id) => Ok(PrefixAtom::Text(check_pred(id, pred_count)?)),
        PrefixAtomSnapshot::NotText(id) => Ok(PrefixAtom::NotText(check_pred(id, pred_count)?)),
        PrefixAtomSnapshot::SpanRegex(id) => Ok(PrefixAtom::SpanRegex(check_pred(id, pred_count)?)),
        PrefixAtomSnapshot::KindEq(word) => Ok(PrefixAtom::KindEq(LiteralWord(word.0))),
        PrefixAtomSnapshot::KindNe(word) => Ok(PrefixAtom::KindNe(LiteralWord(word.0))),
        PrefixAtomSnapshot::KindIn(words) => Ok(PrefixAtom::KindIn(
            words.into_iter().map(|word| LiteralWord(word.0)).collect(),
        )),
        PrefixAtomSnapshot::KindNotIn(words) => Ok(PrefixAtom::KindNotIn(
            words.into_iter().map(|word| LiteralWord(word.0)).collect(),
        )),
    }
}

/// Convert a [`PrefixExpr`] into its snapshot tree.
fn snap_expr(expr: &PrefixExpr) -> PrefixExprSnapshot {
    match expr {
        PrefixExpr::Atom(atom) => PrefixExprSnapshot::Atom(snap_atom(atom)),
        PrefixExpr::Not(inner) => PrefixExprSnapshot::Not(Box::new(snap_expr(inner))),
        PrefixExpr::And(items) => PrefixExprSnapshot::And(items.iter().map(snap_expr).collect()),
        PrefixExpr::Or(items) => PrefixExprSnapshot::Or(items.iter().map(snap_expr).collect()),
    }
}

/// Restore and bounds-check a [`PrefixExprSnapshot`].
fn restore_expr(
    expr: PrefixExprSnapshot,
    pred_count: Count,
) -> Result<PrefixExpr, PreparedRestoreFault> {
    match expr {
        PrefixExprSnapshot::Atom(atom) => Ok(PrefixExpr::Atom(restore_atom(atom, pred_count)?)),
        PrefixExprSnapshot::Not(inner) => {
            Ok(PrefixExpr::Not(Box::new(restore_expr(*inner, pred_count)?)))
        }
        PrefixExprSnapshot::And(items) => {
            let restored = items
                .into_iter()
                .map(|item| restore_expr(item, pred_count))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(PrefixExpr::And(restored.into_boxed_slice()))
        }
        PrefixExprSnapshot::Or(items) => {
            let restored = items
                .into_iter()
                .map(|item| restore_expr(item, pred_count))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(PrefixExpr::Or(restored.into_boxed_slice()))
        }
    }
}

/// Convert a [`PrefixCondition`] into its snapshot form.
fn snap_condition(cond: &PrefixCondition) -> PrefixConditionSnapshot {
    match cond {
        PrefixCondition::Always => PrefixConditionSnapshot::Always,
        PrefixCondition::All(atoms) => {
            PrefixConditionSnapshot::All(atoms.iter().map(snap_atom).collect())
        }
        PrefixCondition::Tree(expr) => PrefixConditionSnapshot::Tree(snap_expr(expr)),
    }
}

/// Restore and bounds-check a [`PrefixConditionSnapshot`].
fn restore_condition(
    cond: PrefixConditionSnapshot,
    pred_count: Count,
) -> Result<PrefixCondition, PreparedRestoreFault> {
    match cond {
        PrefixConditionSnapshot::Always => Ok(PrefixCondition::Always),
        PrefixConditionSnapshot::All(atoms) => {
            let restored = atoms
                .into_iter()
                .map(|atom| restore_atom(atom, pred_count))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(PrefixCondition::All(restored.into_boxed_slice()))
        }
        PrefixConditionSnapshot::Tree(expr) => {
            Ok(PrefixCondition::Tree(restore_expr(expr, pred_count)?))
        }
    }
}

/// Convert a [`FieldCondition`] into its snapshot form.
fn snap_field(field: &FieldCondition) -> FieldConditionSnapshot {
    match field {
        FieldCondition::Positive {
            words,
            matches_empty,
        } => FieldConditionSnapshot::Positive {
            words: words.iter().map(|word| SnapshotWord(word.0)).collect(),
            matches_empty: *matches_empty,
        },
        FieldCondition::Negative {
            words,
            matches_empty,
        } => FieldConditionSnapshot::Negative {
            words: words.iter().map(|word| SnapshotWord(word.0)).collect(),
            matches_empty: *matches_empty,
        },
    }
}

/// Restore a [`FieldConditionSnapshot`].
fn restore_field(field: FieldConditionSnapshot) -> FieldCondition {
    match field {
        FieldConditionSnapshot::Positive {
            words,
            matches_empty,
        } => FieldCondition::Positive {
            words: words.into_iter().map(|word| LiteralWord(word.0)).collect(),
            matches_empty,
        },
        FieldConditionSnapshot::Negative {
            words,
            matches_empty,
        } => FieldCondition::Negative {
            words: words.into_iter().map(|word| LiteralWord(word.0)).collect(),
            matches_empty,
        },
    }
}

/// Convert a [`NodeCheck`] into its snapshot form.
fn snap_node_check(check: &NodeCheck) -> NodeCheckSnapshot {
    NodeCheckSnapshot {
        kinds: check
            .required_kinds
            .iter()
            .map(|word| SnapshotWord(word.0))
            .collect(),
        cond: snap_condition(&check.condition),
        field_cond: snap_field(&check.field),
        flags: NodeCheckFlags {
            must_have_parent: check.must_have_parent,
            reads_base_text: check.reads_base_text,
            needs_text: check.needs_text,
            needs_span: check.needs_span,
        },
        seed_matcher: match check.seed {
            None => OptionalSeed::Absent,
            Some(id) => OptionalSeed::Matcher(MatcherIndex(id.0)),
        },
    }
}

/// Restore and bounds-check a [`NodeCheckSnapshot`].
fn restore_node_check(
    check: NodeCheckSnapshot,
    pred_count: Count,
    matcher_count: Count,
) -> Result<NodeCheck, PreparedRestoreFault> {
    let seed = match check.seed_matcher {
        OptionalSeed::Absent => None,
        OptionalSeed::Matcher(id) => {
            let idx =
                usize::try_from(id.0).map_err(|_err| PreparedRestoreFault::InvalidPrefixIndex)?;
            if idx >= usize::from(matcher_count) {
                return Err(PreparedRestoreFault::InvalidPrefixIndex);
            }
            Some(PrefixMatcherId(id.0))
        }
    };
    Ok(NodeCheck {
        required_kinds: check
            .kinds
            .into_iter()
            .map(|word| LiteralWord(word.0))
            .collect(),
        condition: restore_condition(check.cond, pred_count)?,
        field: restore_field(check.field_cond),
        must_have_parent: check.flags.must_have_parent,
        reads_base_text: check.flags.reads_base_text,
        needs_text: check.flags.needs_text,
        needs_span: check.flags.needs_span,
        seed,
    })
}

/// Snapshot one [`ExistentialCheck`].
fn snap_check(check: &ExistentialCheck) -> ExistentialCheckSnapshot {
    ExistentialCheckSnapshot {
        host_reg: PatternRegIndex(check.host.0),
        check_polarity: match check.polarity {
            CheckPolarity::Exists => CheckPolaritySnapshot::Exists,
            CheckPolarity::NotExists => CheckPolaritySnapshot::NotExists,
        },
        host_check: snap_node_check(&check.host_cond),
        probe_steps: check
            .steps
            .iter()
            .map(|step| match step {
                ProbeStep::ToParent {
                    child_field,
                    target,
                } => ProbeStepSnapshot::ToParent {
                    child_field: snap_field(child_field),
                    target: snap_node_check(target),
                },
                ProbeStep::ToChild { target } => ProbeStepSnapshot::ToChild {
                    target: snap_node_check(target),
                },
                ProbeStep::ToSibling {
                    self_field,
                    ordinal_cmp,
                    target,
                } => ProbeStepSnapshot::ToSibling {
                    self_field: snap_field(self_field),
                    ordinal_cmp: match *ordinal_cmp {
                        None => OptionalComparator::Absent,
                        Some(cmp) => OptionalComparator::Required(cmp),
                    },
                    target: snap_node_check(target),
                },
                ProbeStep::Axis {
                    direction,
                    domain,
                    target,
                } => ProbeStepSnapshot::Axis {
                    direction: snap_axis_dir(*direction),
                    domain: snap_node_check(domain),
                    target: snap_node_check(target),
                },
            })
            .collect(),
    }
}

/// Snapshot all anchor plans for a [`TreePattern`].
fn snap_anchors(anchors: &[AnchorPlan]) -> Vec<AnchorPlanSnapshot> {
    anchors
        .iter()
        .map(|plan| AnchorPlanSnapshot {
            anchor_reg: PatternRegIndex(plan.anchor.0),
            hop_ops: plan
                .hops
                .iter()
                .map(|hop| match *hop {
                    HopOp::ToParent { from, target } => HopOpSnapshot::ToParent {
                        from: PatternRegIndex(from.0),
                        target: PatternRegIndex(target.0),
                    },
                    HopOp::ToChild { from, target } => HopOpSnapshot::ToChild {
                        from: PatternRegIndex(from.0),
                        target: PatternRegIndex(target.0),
                    },
                    HopOp::VerifyParent { child, parent } => HopOpSnapshot::VerifyParent {
                        child: PatternRegIndex(child.0),
                        parent: PatternRegIndex(parent.0),
                    },
                    HopOp::Axis { from, target, axis } => HopOpSnapshot::Axis {
                        from: PatternRegIndex(from.0),
                        target: PatternRegIndex(target.0),
                        axis: AxisIndex(axis.0),
                    },
                })
                .collect(),
            weight: BranchWeight(plan.branch_weight.0),
        })
        .collect()
}

/// Convert compiled data and validate it on restore.
#[derive(Clone, Debug)]
pub(super) struct PrefixPatternSnapshotService<I> {
    /// Recorder chosen by the owner.
    instruments: I,
}
impl<I: Instruments> PrefixPatternSnapshotService<I> {
    /// Bind dependencies once for encoding and restoration.
    #[must_use = "use the configured service"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> PrefixPatternSnapshotServicePort for PrefixPatternSnapshotService<I> {
    fn snap_condition(&self, cond: &PrefixCondition) -> PrefixConditionSnapshot {
        snap_condition(cond)
    }
    fn restore_condition(
        &self,
        cond: PrefixConditionSnapshot,
        pred_count: Count,
    ) -> Result<PrefixCondition, PreparedRestoreFault> {
        restore_condition(cond, pred_count)
    }
    fn restore_tree_pattern(
        &self,
        pat: TreePatternSnapshot,
        pred_count: Count,
        matcher_count: Count,
    ) -> Result<TreePattern, PreparedRestoreFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::restore_tree_pattern)).into(),
            || restore_tree_pattern(pat, pred_count, matcher_count),
        )
    }
    fn snap_tree_pattern(&self, pat: &TreePattern) -> TreePatternSnapshot {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::snap_tree_pattern)).into(),
            || TreePatternSnapshot {
                reg_nodes: pat.nodes.iter().map(snap_node_check).collect(),
                axis_specs: pat
                    .axes
                    .iter()
                    .map(|axis| PatternAxisSpecSnapshot {
                        axis_dir: snap_axis_dir(axis.direction),
                        domain_check: snap_node_check(&axis.domain),
                        exists_mark: axis.exists,
                    })
                    .collect(),
                pattern_guards: pat
                    .guards
                    .iter()
                    .map(|guard| match *guard {
                        PatternGuard::RegNe(left, right) => PatternGuardSnapshot::RegNe(
                            PatternRegIndex(left.0),
                            PatternRegIndex(right.0),
                        ),
                        PatternGuard::OrdinalCmp(left, right, op) => {
                            PatternGuardSnapshot::OrdinalCmp(
                                PatternRegIndex(left.0),
                                PatternRegIndex(right.0),
                                op,
                            )
                        }
                        PatternGuard::OrdinalLit(reg, op, lit) => PatternGuardSnapshot::OrdinalLit(
                            PatternRegIndex(reg.0),
                            op,
                            OrdinalValue(lit.0),
                        ),
                        PatternGuard::ChildCountLit(reg, idx, op, lit) => {
                            PatternGuardSnapshot::ChildCountLit(
                                PatternRegIndex(reg.0),
                                ChildCountIndex(idx.0),
                                op,
                                SignedCount(lit.0),
                            )
                        }
                    })
                    .collect(),
                witness_checks: pat.checks.iter().map(snap_check).collect(),
                count_specs: pat
                    .child_counts
                    .iter()
                    .map(|spec| ChildCountSpecSnapshot {
                        child_check: snap_node_check(&spec.child_check),
                        child_ordinals: spec
                            .child_ordinals
                            .iter()
                            .map(|guard| ChildOrdinalGuardSnapshot {
                                op: guard.op,
                                ordinal: OrdinalValue(guard.ordinal.0),
                            })
                            .collect(),
                    })
                    .collect(),
                anchor_plans: snap_anchors(&pat.anchors),
                emitted_regs: pat
                    .emit_regs
                    .iter()
                    .map(|reg| PatternRegIndex(reg.0))
                    .collect(),
                demands: PatternDemandSnapshot {
                    upstream_text_kinds: pat
                        .upstream_text_kinds
                        .iter()
                        .map(|word| SnapshotWord(word.0))
                        .collect(),
                    upstream_text_fields: pat
                        .upstream_text_fields
                        .iter()
                        .map(|word| SnapshotWord(word.0))
                        .collect(),
                    rhs_text_kinds: pat
                        .rhs_text_kinds
                        .iter()
                        .map(|word| SnapshotWord(word.0))
                        .collect(),
                    rhs_text_fields: pat
                        .rhs_text_fields
                        .iter()
                        .map(|word| SnapshotWord(word.0))
                        .collect(),
                    upstream_all_spans: pat.upstream_all_spans,
                    rhs_all_spans: pat.rhs_all_spans,
                },
            },
        )
    }
}

/// Validate a register index against `reg_count`.
fn check_reg(reg: PatternRegIndex, reg_count: Count) -> Result<PrefixReg, PreparedRestoreFault> {
    if usize::from(reg.0) >= usize::from(reg_count) {
        return Err(PreparedRestoreFault::InvalidPrefixRegister);
    }
    Ok(PrefixReg(reg.0))
}

/// Restore and validate pattern guards.
fn restore_guards(
    guards: Vec<PatternGuardSnapshot>,
    reg_count: Count,
    child_count_len: Count,
) -> Result<Box<[PatternGuard]>, PreparedRestoreFault> {
    guards
        .into_iter()
        .map(|guard| match guard {
            PatternGuardSnapshot::RegNe(left, right) => Ok(PatternGuard::RegNe(
                check_reg(left, reg_count)?,
                check_reg(right, reg_count)?,
            )),
            PatternGuardSnapshot::OrdinalCmp(left, right, op) => Ok(PatternGuard::OrdinalCmp(
                check_reg(left, reg_count)?,
                check_reg(right, reg_count)?,
                op,
            )),
            PatternGuardSnapshot::OrdinalLit(reg, op, lit) => Ok(PatternGuard::OrdinalLit(
                check_reg(reg, reg_count)?,
                op,
                PatternChildOrdinal(lit.0),
            )),
            PatternGuardSnapshot::ChildCountLit(reg, idx, op, lit) => {
                if usize::from(idx.0) >= usize::from(child_count_len) {
                    return Err(PreparedRestoreFault::InvalidPrefixIndex);
                }
                Ok(PatternGuard::ChildCountLit(
                    check_reg(reg, reg_count)?,
                    ChildCountIdx(idx.0),
                    op,
                    PatternCountLit(lit.0),
                ))
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into_boxed_slice)
}

/// Restore and validate one existential witness check.
fn restore_check(
    check: ExistentialCheckSnapshot,
    reg_count: Count,
    pred_count: Count,
    matcher_count: Count,
) -> Result<ExistentialCheck, PreparedRestoreFault> {
    let host = check_reg(check.host_reg, reg_count)?;
    let polarity = match check.check_polarity {
        CheckPolaritySnapshot::Exists => CheckPolarity::Exists,
        CheckPolaritySnapshot::NotExists => CheckPolarity::NotExists,
    };
    let host_cond = restore_node_check(check.host_check, pred_count, matcher_count)?;
    let steps = check
        .probe_steps
        .into_iter()
        .map(|step| match step {
            ProbeStepSnapshot::ToParent {
                child_field,
                target,
            } => Ok(ProbeStep::ToParent {
                child_field: restore_field(child_field),
                target: restore_node_check(target, pred_count, matcher_count)?,
            }),
            ProbeStepSnapshot::ToChild { target } => Ok(ProbeStep::ToChild {
                target: restore_node_check(target, pred_count, matcher_count)?,
            }),
            ProbeStepSnapshot::ToSibling {
                self_field,
                ordinal_cmp,
                target,
            } => Ok(ProbeStep::ToSibling {
                self_field: restore_field(self_field),
                ordinal_cmp: match ordinal_cmp {
                    OptionalComparator::Absent => None,
                    OptionalComparator::Required(cmp) => Some(cmp),
                },
                target: restore_node_check(target, pred_count, matcher_count)?,
            }),
            ProbeStepSnapshot::Axis {
                direction,
                domain,
                target,
            } => Ok(ProbeStep::Axis {
                direction: restore_axis_dir(direction),
                domain: restore_node_check(domain, pred_count, matcher_count)?,
                target: restore_node_check(target, pred_count, matcher_count)?,
            }),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ExistentialCheck {
        host,
        polarity,
        host_cond,
        steps: steps.into_boxed_slice(),
    })
}

/// Restore and validate anchor plans.
fn restore_anchors(
    anchors: Vec<AnchorPlanSnapshot>,
    reg_count: Count,
    axis_count: Count,
) -> Result<Box<[AnchorPlan]>, PreparedRestoreFault> {
    if anchors.is_empty() {
        return Err(PreparedRestoreFault::InvalidPrefixIndex);
    }
    anchors
        .into_iter()
        .map(|plan| {
            let anchor = check_reg(plan.anchor_reg, reg_count)?;
            let hops = plan
                .hop_ops
                .into_iter()
                .map(|hop| match hop {
                    HopOpSnapshot::ToParent { from, target } => Ok(HopOp::ToParent {
                        from: check_reg(from, reg_count)?,
                        target: check_reg(target, reg_count)?,
                    }),
                    HopOpSnapshot::ToChild { from, target } => Ok(HopOp::ToChild {
                        from: check_reg(from, reg_count)?,
                        target: check_reg(target, reg_count)?,
                    }),
                    HopOpSnapshot::VerifyParent { child, parent } => Ok(HopOp::VerifyParent {
                        child: check_reg(child, reg_count)?,
                        parent: check_reg(parent, reg_count)?,
                    }),
                    HopOpSnapshot::Axis { from, target, axis } => {
                        if usize::from(axis.0) >= usize::from(axis_count) {
                            return Err(PreparedRestoreFault::InvalidPrefixIndex);
                        }
                        Ok(HopOp::Axis {
                            from: check_reg(from, reg_count)?,
                            target: check_reg(target, reg_count)?,
                            axis: PatternAxisIdx(axis.0),
                        })
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(AnchorPlan {
                anchor,
                hops: hops.into_boxed_slice(),
                branch_weight: AnchorWeight(plan.weight.0),
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into_boxed_slice)
}

/// Restore and validate a [`TreePatternSnapshot`].
fn restore_tree_pattern(
    pat: TreePatternSnapshot,
    pred_count: Count,
    matcher_count: Count,
) -> Result<TreePattern, PreparedRestoreFault> {
    let raw_regs = pat.reg_nodes.len();
    if raw_regs == 0 || raw_regs > MAX_PATTERN_REGS {
        return Err(PreparedRestoreFault::InvalidPrefixRegister);
    }
    let reg_count = Count::from(raw_regs);
    let nodes = pat
        .reg_nodes
        .into_iter()
        .map(|node| restore_node_check(node, pred_count, matcher_count))
        .collect::<Result<Vec<_>, _>>()?;
    let axes = pat
        .axis_specs
        .into_iter()
        .map(|axis| {
            Ok(PatternAxisSpec {
                direction: restore_axis_dir(axis.axis_dir),
                domain: restore_node_check(axis.domain_check, pred_count, matcher_count)?,
                exists: axis.exists_mark,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let child_counts = pat
        .count_specs
        .into_iter()
        .map(|spec| {
            Ok(ChildCountSpec {
                child_check: restore_node_check(spec.child_check, pred_count, matcher_count)?,
                child_ordinals: spec
                    .child_ordinals
                    .into_iter()
                    .map(|guard| ChildOrdinalGuard {
                        op: guard.op,
                        ordinal: PatternChildOrdinal(guard.ordinal.0),
                    })
                    .collect(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let guards = restore_guards(
        pat.pattern_guards,
        reg_count,
        Count::from(child_counts.len()),
    )?;
    let checks = pat
        .witness_checks
        .into_iter()
        .map(|check| restore_check(check, reg_count, pred_count, matcher_count))
        .collect::<Result<Vec<_>, _>>()?;
    let anchors = restore_anchors(pat.anchor_plans, reg_count, Count::from(axes.len()))?;
    if pat.emitted_regs.is_empty() || pat.emitted_regs.len() > MAX_PATTERN_REGS {
        return Err(PreparedRestoreFault::InvalidPrefixRegister);
    }
    let emit_regs = pat
        .emitted_regs
        .into_iter()
        .map(|reg| check_reg(reg, reg_count))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TreePattern {
        nodes: nodes.into_boxed_slice(),
        axes: axes.into_boxed_slice(),
        guards,
        checks: checks.into_boxed_slice(),
        child_counts: child_counts.into_boxed_slice(),
        anchors,
        emit_regs: emit_regs.into_boxed_slice(),
        upstream_text_kinds: pat
            .demands
            .upstream_text_kinds
            .into_iter()
            .map(|word| LiteralWord(word.0))
            .collect(),
        upstream_text_fields: pat
            .demands
            .upstream_text_fields
            .into_iter()
            .map(|word| LiteralWord(word.0))
            .collect(),
        rhs_text_kinds: pat
            .demands
            .rhs_text_kinds
            .into_iter()
            .map(|word| LiteralWord(word.0))
            .collect(),
        rhs_text_fields: pat
            .demands
            .rhs_text_fields
            .into_iter()
            .map(|word| LiteralWord(word.0))
            .collect(),
        upstream_all_spans: pat.demands.upstream_all_spans,
        rhs_all_spans: pat.demands.rhs_all_spans,
    })
}
