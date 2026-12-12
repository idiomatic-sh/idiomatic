//! Direct binary wire encoding and decoding for [`TreePatternSnapshot`] and nested prefix
//! condition/check types.

use super::super::super::types::PackDecodeFault;
use super::super::operator_codec::service::{
    dec_comparator, dec_exists_mark, dec_presence, enc_comparator, enc_exists_mark, enc_presence,
};
use super::super::pack_wire::service::{
    descend_depth, read_i64, read_tag, read_u8, read_u32, read_u64, read_vec, write_i64,
    write_slice, write_tag, write_u8, write_u32, write_u64,
};
use super::super::pack_wire::types::{
    WireDepth, WireI64, WireReader, WireTag, WireU8, WireU32, WireU64, WireWriter,
};
use ryo_operators::{
    AnchorPlanSnapshot, AxisIndex, AxisPatternDirSnapshot, BranchWeight, CheckPolaritySnapshot,
    ChildCountIndex, ChildCountSpecSnapshot, ChildOrdinalGuardSnapshot, ExistentialCheckSnapshot,
    FieldConditionSnapshot, HopOpSnapshot, MatcherIndex, NodeCheckFlags, NodeCheckSnapshot,
    OptionalComparator, OptionalSeed, OrdinalValue, PatternAxisSpecSnapshot, PatternDemandSnapshot,
    PatternGuardSnapshot, PatternRegIndex, PredicateIndex, PrefixAtomSnapshot,
    PrefixConditionSnapshot, PrefixExprSnapshot, ProbeStepSnapshot, SignedCount, SnapshotWord,
    TreePatternSnapshot,
};

/// Write a slice of [`SnapshotWord`]s.
pub(crate) fn enc_words(writer: &mut WireWriter, words: &[SnapshotWord]) {
    write_slice(writer, words, |buf, word| {
        write_u64(buf, WireU64(word.0));
    });
}

/// Read a vector of [`SnapshotWord`]s.
pub(crate) fn dec_words(reader: &mut WireReader<'_>) -> Result<Vec<SnapshotWord>, PackDecodeFault> {
    read_vec(reader, |cur| Ok(SnapshotWord(read_u64(cur)?.0)))
}

/// Write [`AxisPatternDirSnapshot`].
fn enc_axis_dir(writer: &mut WireWriter, dir: AxisPatternDirSnapshot) {
    let tag = match dir {
        AxisPatternDirSnapshot::Parent => 0_u8,
        AxisPatternDirSnapshot::Child => 1_u8,
        AxisPatternDirSnapshot::Ancestor => 2_u8,
        AxisPatternDirSnapshot::NearestAncestor => 3_u8,
        AxisPatternDirSnapshot::NextSibling => 4_u8,
        AxisPatternDirSnapshot::PreviousSibling => 5_u8,
        AxisPatternDirSnapshot::Descendant => 6_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read [`AxisPatternDirSnapshot`].
fn dec_axis_dir(reader: &mut WireReader<'_>) -> Result<AxisPatternDirSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(AxisPatternDirSnapshot::Parent),
        1_u8 => Ok(AxisPatternDirSnapshot::Child),
        2_u8 => Ok(AxisPatternDirSnapshot::Ancestor),
        3_u8 => Ok(AxisPatternDirSnapshot::NearestAncestor),
        4_u8 => Ok(AxisPatternDirSnapshot::NextSibling),
        5_u8 => Ok(AxisPatternDirSnapshot::PreviousSibling),
        6_u8 => Ok(AxisPatternDirSnapshot::Descendant),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`PrefixAtomSnapshot`].
fn enc_atom(writer: &mut WireWriter, atom: &PrefixAtomSnapshot) {
    match atom {
        PrefixAtomSnapshot::Text(id) => {
            write_tag(writer, WireTag(0_u8));
            write_u32(writer, WireU32(id.0));
        }
        PrefixAtomSnapshot::NotText(id) => {
            write_tag(writer, WireTag(1_u8));
            write_u32(writer, WireU32(id.0));
        }
        PrefixAtomSnapshot::SpanRegex(id) => {
            write_tag(writer, WireTag(2_u8));
            write_u32(writer, WireU32(id.0));
        }
        PrefixAtomSnapshot::KindEq(word) => {
            write_tag(writer, WireTag(3_u8));
            write_u64(writer, WireU64(word.0));
        }
        PrefixAtomSnapshot::KindNe(word) => {
            write_tag(writer, WireTag(4_u8));
            write_u64(writer, WireU64(word.0));
        }
        PrefixAtomSnapshot::KindIn(words) => {
            write_tag(writer, WireTag(5_u8));
            enc_words(writer, words);
        }
        PrefixAtomSnapshot::KindNotIn(words) => {
            write_tag(writer, WireTag(6_u8));
            enc_words(writer, words);
        }
    }
}

/// Read [`PrefixAtomSnapshot`].
fn dec_atom(reader: &mut WireReader<'_>) -> Result<PrefixAtomSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(PrefixAtomSnapshot::Text(PredicateIndex(
            read_u32(reader)?.0,
        ))),
        1_u8 => Ok(PrefixAtomSnapshot::NotText(PredicateIndex(
            read_u32(reader)?.0,
        ))),
        2_u8 => Ok(PrefixAtomSnapshot::SpanRegex(PredicateIndex(
            read_u32(reader)?.0,
        ))),
        3_u8 => Ok(PrefixAtomSnapshot::KindEq(SnapshotWord(
            read_u64(reader)?.0,
        ))),
        4_u8 => Ok(PrefixAtomSnapshot::KindNe(SnapshotWord(
            read_u64(reader)?.0,
        ))),
        5_u8 => Ok(PrefixAtomSnapshot::KindIn(dec_words(reader)?)),
        6_u8 => Ok(PrefixAtomSnapshot::KindNotIn(dec_words(reader)?)),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`PrefixExprSnapshot`].
fn enc_expr(writer: &mut WireWriter, expr: &PrefixExprSnapshot) {
    match expr {
        PrefixExprSnapshot::Atom(atom) => {
            write_tag(writer, WireTag(0_u8));
            enc_atom(writer, atom);
        }
        PrefixExprSnapshot::Not(inner) => {
            write_tag(writer, WireTag(1_u8));
            enc_expr(writer, inner);
        }
        PrefixExprSnapshot::And(items) => {
            write_tag(writer, WireTag(2_u8));
            write_slice(writer, items, enc_expr);
        }
        PrefixExprSnapshot::Or(items) => {
            write_tag(writer, WireTag(3_u8));
            write_slice(writer, items, enc_expr);
        }
    }
}

/// Read [`PrefixExprSnapshot`] with bounded nesting depth.
fn dec_expr(
    reader: &mut WireReader<'_>,
    depth: WireDepth,
) -> Result<PrefixExprSnapshot, PackDecodeFault> {
    let next = descend_depth(depth)?;
    match read_tag(reader)?.0 {
        0_u8 => Ok(PrefixExprSnapshot::Atom(dec_atom(reader)?)),
        1_u8 => Ok(PrefixExprSnapshot::Not(Box::new(dec_expr(reader, next)?))),
        2_u8 => Ok(PrefixExprSnapshot::And(read_vec(reader, |cur| {
            dec_expr(cur, next)
        })?)),
        3_u8 => Ok(PrefixExprSnapshot::Or(read_vec(reader, |cur| {
            dec_expr(cur, next)
        })?)),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Condition writer for the single-node matcher variant.
#[derive(Debug)]
pub(crate) struct NodeFilterEncoder<I> {
    /// Root load recorder.
    instruments: I,
}

impl<I: instrumentation::Instruments> NodeFilterEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Condition writer for the single-node matcher variant.
    pub(crate) fn enc_node_filter(
        &self,
        writer: &mut WireWriter,
        kinds: &[SnapshotWord],
        condition: &PrefixConditionSnapshot,
    ) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_node_filter)).into(),
            || {
                enc_words(writer, kinds);
                enc_cond(writer, condition);
            },
        );
    }
}

/// Write [`PrefixConditionSnapshot`].
fn enc_cond(writer: &mut WireWriter, cond: &PrefixConditionSnapshot) {
    match cond {
        PrefixConditionSnapshot::Always => write_tag(writer, WireTag(0_u8)),
        PrefixConditionSnapshot::All(atoms) => {
            write_tag(writer, WireTag(1_u8));
            write_slice(writer, atoms, enc_atom);
        }
        PrefixConditionSnapshot::Tree(expr) => {
            write_tag(writer, WireTag(2_u8));
            enc_expr(writer, expr);
        }
    }
}

/// Read [`PrefixConditionSnapshot`].
pub(crate) fn dec_cond(
    reader: &mut WireReader<'_>,
) -> Result<PrefixConditionSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(PrefixConditionSnapshot::Always),
        1_u8 => Ok(PrefixConditionSnapshot::All(read_vec(reader, dec_atom)?)),
        2_u8 => Ok(PrefixConditionSnapshot::Tree(dec_expr(
            reader,
            WireDepth(0_u8),
        )?)),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`FieldConditionSnapshot`].
fn enc_field(writer: &mut WireWriter, field: &FieldConditionSnapshot) {
    match field {
        FieldConditionSnapshot::Positive {
            words,
            matches_empty,
        } => {
            write_tag(writer, WireTag(0_u8));
            enc_words(writer, words);
            enc_presence(writer, *matches_empty);
        }
        FieldConditionSnapshot::Negative {
            words,
            matches_empty,
        } => {
            write_tag(writer, WireTag(1_u8));
            enc_words(writer, words);
            enc_presence(writer, *matches_empty);
        }
    }
}

/// Read [`FieldConditionSnapshot`].
fn dec_field(reader: &mut WireReader<'_>) -> Result<FieldConditionSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(FieldConditionSnapshot::Positive {
            words: dec_words(reader)?,
            matches_empty: dec_presence(reader)?,
        }),
        1_u8 => Ok(FieldConditionSnapshot::Negative {
            words: dec_words(reader)?,
            matches_empty: dec_presence(reader)?,
        }),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`NodeCheckSnapshot`].
fn enc_node_check(writer: &mut WireWriter, check: &NodeCheckSnapshot) {
    enc_words(writer, &check.kinds);
    enc_cond(writer, &check.cond);
    enc_field(writer, &check.field_cond);
    enc_presence(writer, check.flags.must_have_parent);
    enc_presence(writer, check.flags.reads_base_text);
    enc_presence(writer, check.flags.needs_text);
    enc_presence(writer, check.flags.needs_span);
    match check.seed_matcher {
        OptionalSeed::Absent => write_tag(writer, WireTag(0_u8)),
        OptionalSeed::Matcher(id) => {
            write_tag(writer, WireTag(1_u8));
            write_u32(writer, WireU32(id.0));
        }
    }
}

/// Read [`NodeCheckSnapshot`].
fn dec_node_check(reader: &mut WireReader<'_>) -> Result<NodeCheckSnapshot, PackDecodeFault> {
    let kinds = dec_words(reader)?;
    let cond = dec_cond(reader)?;
    let field_cond = dec_field(reader)?;
    let flags = NodeCheckFlags {
        must_have_parent: dec_presence(reader)?,
        reads_base_text: dec_presence(reader)?,
        needs_text: dec_presence(reader)?,
        needs_span: dec_presence(reader)?,
    };
    let seed_matcher = match read_tag(reader)?.0 {
        0_u8 => OptionalSeed::Absent,
        1_u8 => OptionalSeed::Matcher(MatcherIndex(read_u32(reader)?.0)),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    Ok(NodeCheckSnapshot {
        kinds,
        cond,
        field_cond,
        flags,
        seed_matcher,
    })
}

/// Write [`ExistentialCheckSnapshot`].
fn enc_check(writer: &mut WireWriter, check: &ExistentialCheckSnapshot) {
    write_u8(writer, WireU8(check.host_reg.0));
    let pol = match check.check_polarity {
        CheckPolaritySnapshot::Exists => 0_u8,
        CheckPolaritySnapshot::NotExists => 1_u8,
    };
    write_tag(writer, WireTag(pol));
    enc_node_check(writer, &check.host_check);
    write_slice(writer, &check.probe_steps, |buf, step| match step {
        ProbeStepSnapshot::ToParent {
            child_field,
            target,
        } => {
            write_tag(buf, WireTag(0_u8));
            enc_field(buf, child_field);
            enc_node_check(buf, target);
        }
        ProbeStepSnapshot::ToChild { target } => {
            write_tag(buf, WireTag(1_u8));
            enc_node_check(buf, target);
        }
        ProbeStepSnapshot::ToSibling {
            self_field,
            ordinal_cmp,
            target,
        } => {
            write_tag(buf, WireTag(2_u8));
            enc_field(buf, self_field);
            match ordinal_cmp {
                OptionalComparator::Absent => write_tag(buf, WireTag(0_u8)),
                OptionalComparator::Required(op) => {
                    write_tag(buf, WireTag(1_u8));
                    enc_comparator(buf, *op);
                }
            }
            enc_node_check(buf, target);
        }
        ProbeStepSnapshot::Axis {
            direction,
            domain,
            target,
        } => {
            write_tag(buf, WireTag(3_u8));
            enc_axis_dir(buf, *direction);
            enc_node_check(buf, domain);
            enc_node_check(buf, target);
        }
    });
}

/// Read [`ExistentialCheckSnapshot`].
fn dec_check(reader: &mut WireReader<'_>) -> Result<ExistentialCheckSnapshot, PackDecodeFault> {
    let host_reg = PatternRegIndex(read_u8(reader)?.0);
    let check_polarity = match read_tag(reader)?.0 {
        0_u8 => CheckPolaritySnapshot::Exists,
        1_u8 => CheckPolaritySnapshot::NotExists,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let host_check = dec_node_check(reader)?;
    let probe_steps = read_vec(reader, |cur| match read_tag(cur)?.0 {
        0_u8 => Ok(ProbeStepSnapshot::ToParent {
            child_field: dec_field(cur)?,
            target: dec_node_check(cur)?,
        }),
        1_u8 => Ok(ProbeStepSnapshot::ToChild {
            target: dec_node_check(cur)?,
        }),
        2_u8 => {
            let self_field = dec_field(cur)?;
            let ordinal_cmp = match read_tag(cur)?.0 {
                0_u8 => OptionalComparator::Absent,
                1_u8 => OptionalComparator::Required(dec_comparator(cur)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            Ok(ProbeStepSnapshot::ToSibling {
                self_field,
                ordinal_cmp,
                target: dec_node_check(cur)?,
            })
        }
        3_u8 => Ok(ProbeStepSnapshot::Axis {
            direction: dec_axis_dir(cur)?,
            domain: dec_node_check(cur)?,
            target: dec_node_check(cur)?,
        }),
        _ => Err(PackDecodeFault::InvalidPayload),
    })?;
    Ok(ExistentialCheckSnapshot {
        host_reg,
        check_polarity,
        host_check,
        probe_steps,
    })
}

/// Write [`TreePatternSnapshot`].
pub(crate) fn enc_tree_pattern(writer: &mut WireWriter, pat: &TreePatternSnapshot) {
    write_slice(writer, &pat.reg_nodes, enc_node_check);
    write_slice(writer, &pat.axis_specs, |buf, axis| {
        enc_axis_dir(buf, axis.axis_dir);
        enc_node_check(buf, &axis.domain_check);
        enc_exists_mark(buf, axis.exists_mark);
    });
    write_slice(writer, &pat.pattern_guards, |buf, guard| match *guard {
        PatternGuardSnapshot::RegNe(lhs, rhs) => {
            write_tag(buf, WireTag(0_u8));
            write_u8(buf, WireU8(lhs.0));
            write_u8(buf, WireU8(rhs.0));
        }
        PatternGuardSnapshot::OrdinalCmp(lhs, rhs, op) => {
            write_tag(buf, WireTag(1_u8));
            write_u8(buf, WireU8(lhs.0));
            write_u8(buf, WireU8(rhs.0));
            enc_comparator(buf, op);
        }
        PatternGuardSnapshot::OrdinalLit(reg, op, lit) => {
            write_tag(buf, WireTag(2_u8));
            write_u8(buf, WireU8(reg.0));
            enc_comparator(buf, op);
            write_u32(buf, WireU32(lit.0));
        }
        PatternGuardSnapshot::ChildCountLit(reg, idx, op, lit) => {
            write_tag(buf, WireTag(3_u8));
            write_u8(buf, WireU8(reg.0));
            write_u8(buf, WireU8(idx.0));
            enc_comparator(buf, op);
            write_i64(buf, WireI64(lit.0));
        }
    });
    write_slice(writer, &pat.witness_checks, enc_check);
    write_slice(writer, &pat.count_specs, |buf, spec| {
        enc_node_check(buf, &spec.child_check);
        write_slice(buf, &spec.child_ordinals, |inner, ord| {
            enc_comparator(inner, ord.op);
            write_u32(inner, WireU32(ord.ordinal.0));
        });
    });
    write_slice(writer, &pat.anchor_plans, |buf, plan| {
        write_u8(buf, WireU8(plan.anchor_reg.0));
        write_slice(buf, &plan.hop_ops, |inner, hop| match *hop {
            HopOpSnapshot::ToParent { from, target } => {
                write_tag(inner, WireTag(0_u8));
                write_u8(inner, WireU8(from.0));
                write_u8(inner, WireU8(target.0));
            }
            HopOpSnapshot::ToChild { from, target } => {
                write_tag(inner, WireTag(1_u8));
                write_u8(inner, WireU8(from.0));
                write_u8(inner, WireU8(target.0));
            }
            HopOpSnapshot::VerifyParent { child, parent } => {
                write_tag(inner, WireTag(2_u8));
                write_u8(inner, WireU8(child.0));
                write_u8(inner, WireU8(parent.0));
            }
            HopOpSnapshot::Axis { from, target, axis } => {
                write_tag(inner, WireTag(3_u8));
                write_u8(inner, WireU8(from.0));
                write_u8(inner, WireU8(target.0));
                write_u8(inner, WireU8(axis.0));
            }
        });
        write_u8(buf, WireU8(plan.weight.0));
    });
    write_slice(writer, &pat.emitted_regs, |buf, reg| {
        write_u8(buf, WireU8(reg.0));
    });
    enc_words(writer, &pat.demands.upstream_text_kinds);
    enc_words(writer, &pat.demands.upstream_text_fields);
    enc_words(writer, &pat.demands.rhs_text_kinds);
    enc_words(writer, &pat.demands.rhs_text_fields);
    enc_presence(writer, pat.demands.upstream_all_spans);
    enc_presence(writer, pat.demands.rhs_all_spans);
}

/// Read [`TreePatternSnapshot`].
pub(crate) fn dec_tree_pattern(
    reader: &mut WireReader<'_>,
) -> Result<TreePatternSnapshot, PackDecodeFault> {
    let reg_nodes = read_vec(reader, dec_node_check)?;
    let axis_specs = read_vec(reader, |cur| {
        Ok(PatternAxisSpecSnapshot {
            axis_dir: dec_axis_dir(cur)?,
            domain_check: dec_node_check(cur)?,
            exists_mark: dec_exists_mark(cur)?,
        })
    })?;
    let pattern_guards = read_vec(reader, |cur| match read_tag(cur)?.0 {
        0_u8 => Ok(PatternGuardSnapshot::RegNe(
            PatternRegIndex(read_u8(cur)?.0),
            PatternRegIndex(read_u8(cur)?.0),
        )),
        1_u8 => Ok(PatternGuardSnapshot::OrdinalCmp(
            PatternRegIndex(read_u8(cur)?.0),
            PatternRegIndex(read_u8(cur)?.0),
            dec_comparator(cur)?,
        )),
        2_u8 => Ok(PatternGuardSnapshot::OrdinalLit(
            PatternRegIndex(read_u8(cur)?.0),
            dec_comparator(cur)?,
            OrdinalValue(read_u32(cur)?.0),
        )),
        3_u8 => Ok(PatternGuardSnapshot::ChildCountLit(
            PatternRegIndex(read_u8(cur)?.0),
            ChildCountIndex(read_u8(cur)?.0),
            dec_comparator(cur)?,
            SignedCount(read_i64(cur)?.0),
        )),
        _ => Err(PackDecodeFault::InvalidPayload),
    })?;
    let witness_checks = read_vec(reader, dec_check)?;
    let count_specs = read_vec(reader, |cur| {
        Ok(ChildCountSpecSnapshot {
            child_check: dec_node_check(cur)?,
            child_ordinals: read_vec(cur, |inner| {
                Ok(ChildOrdinalGuardSnapshot {
                    op: dec_comparator(inner)?,
                    ordinal: OrdinalValue(read_u32(inner)?.0),
                })
            })?,
        })
    })?;
    let anchor_plans = read_vec(reader, |cur| {
        Ok(AnchorPlanSnapshot {
            anchor_reg: PatternRegIndex(read_u8(cur)?.0),
            hop_ops: read_vec(cur, |inner| match read_tag(inner)?.0 {
                0_u8 => Ok(HopOpSnapshot::ToParent {
                    from: PatternRegIndex(read_u8(inner)?.0),
                    target: PatternRegIndex(read_u8(inner)?.0),
                }),
                1_u8 => Ok(HopOpSnapshot::ToChild {
                    from: PatternRegIndex(read_u8(inner)?.0),
                    target: PatternRegIndex(read_u8(inner)?.0),
                }),
                2_u8 => Ok(HopOpSnapshot::VerifyParent {
                    child: PatternRegIndex(read_u8(inner)?.0),
                    parent: PatternRegIndex(read_u8(inner)?.0),
                }),
                3_u8 => Ok(HopOpSnapshot::Axis {
                    from: PatternRegIndex(read_u8(inner)?.0),
                    target: PatternRegIndex(read_u8(inner)?.0),
                    axis: AxisIndex(read_u8(inner)?.0),
                }),
                _ => Err(PackDecodeFault::InvalidPayload),
            })?,
            weight: BranchWeight(read_u8(cur)?.0),
        })
    })?;
    let emitted_regs = read_vec(reader, |cur| Ok(PatternRegIndex(read_u8(cur)?.0)))?;
    let demands = PatternDemandSnapshot {
        upstream_text_kinds: dec_words(reader)?,
        upstream_text_fields: dec_words(reader)?,
        rhs_text_kinds: dec_words(reader)?,
        rhs_text_fields: dec_words(reader)?,
        upstream_all_spans: dec_presence(reader)?,
        rhs_all_spans: dec_presence(reader)?,
    };
    Ok(TreePatternSnapshot {
        reg_nodes,
        axis_specs,
        pattern_guards,
        witness_checks,
        count_specs,
        anchor_plans,
        emitted_regs,
        demands,
    })
}
