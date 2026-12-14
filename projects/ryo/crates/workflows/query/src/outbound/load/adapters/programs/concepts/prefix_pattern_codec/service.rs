//! Direct binary wire encoding and decoding for [`TreePatternSnapshot`] and nested prefix
//! condition/check types.

use super::super::super::types::CodecPrimitives;
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireI64, WireOwnedBytes, WireTag, WireU8, WireU32, WireU64,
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

use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;

/// Binary wire codec for [`ryo_operators::TreePatternSnapshot`] and nested prefix conditions.
pub(in crate::outbound::load) trait PrefixPatternCodec:
    Send + Sync
{
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write a slice of [`SnapshotWord`]s.
    fn enc_words(&self, encoded: &mut WireOwnedBytes, words: &[SnapshotWord]);
    /// Read a vector of [`SnapshotWord`]s.
    fn dec_words(&self, unread: &mut WireBytes<'_>) -> Result<Vec<SnapshotWord>, PackDecodeFault>;
    /// Write the node kinds and condition for a single-node matcher.
    fn enc_node_filter(
        &self,
        encoded: &mut WireOwnedBytes,
        kinds: &[SnapshotWord],
        condition: &PrefixConditionSnapshot,
    );
    /// Read [`PrefixConditionSnapshot`].
    fn dec_cond(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixConditionSnapshot, PackDecodeFault>;
    /// Write [`TreePatternSnapshot`].
    fn enc_tree_pattern(&self, encoded: &mut WireOwnedBytes, pat: &TreePatternSnapshot);
    /// Read [`TreePatternSnapshot`].
    fn dec_tree_pattern(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<TreePatternSnapshot, PackDecodeFault>;
}

/// [`PrefixPatternCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct PrefixPatternCodecService<W, O, I> {
    /// Shared wire and operator format.
    primitives: CodecPrimitives<W, O>,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    I: instrumentation::Instruments,
> PrefixPatternCodecService<W, O, I>
{
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(
        primitives: CodecPrimitives<W, O>,
        instruments: I,
    ) -> Self {
        Self {
            primitives,
            instruments,
        }
    }

    /// Write [`AxisPatternDirSnapshot`].
    fn enc_axis_dir(&self, encoded: &mut WireOwnedBytes, dir: AxisPatternDirSnapshot) {
        let tag = match dir {
            AxisPatternDirSnapshot::Parent => 0_u8,
            AxisPatternDirSnapshot::Child => 1_u8,
            AxisPatternDirSnapshot::Ancestor => 2_u8,
            AxisPatternDirSnapshot::NearestAncestor => 3_u8,
            AxisPatternDirSnapshot::NextSibling => 4_u8,
            AxisPatternDirSnapshot::PreviousSibling => 5_u8,
            AxisPatternDirSnapshot::Descendant => 6_u8,
        };
        self.primitives.wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`AxisPatternDirSnapshot`].
    fn dec_axis_dir(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<AxisPatternDirSnapshot, PackDecodeFault> {
        match self.primitives.wire.read_tag(unread)?.0 {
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
    fn enc_atom(&self, encoded: &mut WireOwnedBytes, atom: &PrefixAtomSnapshot) {
        let wire = &self.primitives.wire;
        match atom {
            PrefixAtomSnapshot::Text(id) => {
                wire.write_tag(encoded, WireTag(0_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixAtomSnapshot::NotText(id) => {
                wire.write_tag(encoded, WireTag(1_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixAtomSnapshot::SpanRegex(id) => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixAtomSnapshot::KindEq(word) => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_u64(encoded, WireU64(word.0));
            }
            PrefixAtomSnapshot::KindNe(word) => {
                wire.write_tag(encoded, WireTag(4_u8));
                wire.write_u64(encoded, WireU64(word.0));
            }
            PrefixAtomSnapshot::KindIn(words) => {
                wire.write_tag(encoded, WireTag(5_u8));
                self.enc_words(encoded, words);
            }
            PrefixAtomSnapshot::KindNotIn(words) => {
                wire.write_tag(encoded, WireTag(6_u8));
                self.enc_words(encoded, words);
            }
        }
    }

    /// Read [`PrefixAtomSnapshot`].
    fn dec_atom(&self, unread: &mut WireBytes<'_>) -> Result<PrefixAtomSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixAtomSnapshot::Text(PredicateIndex(
                wire.read_u32(unread)?.0,
            ))),
            1_u8 => Ok(PrefixAtomSnapshot::NotText(PredicateIndex(
                wire.read_u32(unread)?.0,
            ))),
            2_u8 => Ok(PrefixAtomSnapshot::SpanRegex(PredicateIndex(
                wire.read_u32(unread)?.0,
            ))),
            3_u8 => Ok(PrefixAtomSnapshot::KindEq(SnapshotWord(
                wire.read_u64(unread)?.0,
            ))),
            4_u8 => Ok(PrefixAtomSnapshot::KindNe(SnapshotWord(
                wire.read_u64(unread)?.0,
            ))),
            5_u8 => Ok(PrefixAtomSnapshot::KindIn(self.dec_words(unread)?)),
            6_u8 => Ok(PrefixAtomSnapshot::KindNotIn(self.dec_words(unread)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PrefixExprSnapshot`].
    fn enc_expr(&self, encoded: &mut WireOwnedBytes, expr: &PrefixExprSnapshot) {
        let wire = &self.primitives.wire;
        match expr {
            PrefixExprSnapshot::Atom(atom) => {
                wire.write_tag(encoded, WireTag(0_u8));
                self.enc_atom(encoded, atom);
            }
            PrefixExprSnapshot::Not(inner) => {
                wire.write_tag(encoded, WireTag(1_u8));
                self.enc_expr(encoded, inner);
            }
            PrefixExprSnapshot::And(items) => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_slice(encoded, items, |buf, item| self.enc_expr(buf, item));
            }
            PrefixExprSnapshot::Or(items) => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_slice(encoded, items, |buf, item| self.enc_expr(buf, item));
            }
        }
    }

    /// Read [`PrefixExprSnapshot`] with bounded nesting depth.
    fn dec_expr(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<PrefixExprSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        let next = wire.descend_depth(depth)?;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixExprSnapshot::Atom(self.dec_atom(unread)?)),
            1_u8 => Ok(PrefixExprSnapshot::Not(Box::new(
                self.dec_expr(unread, next)?,
            ))),
            2_u8 => Ok(PrefixExprSnapshot::And(
                wire.read_vec(unread, |cur| self.dec_expr(cur, next))?,
            )),
            3_u8 => Ok(PrefixExprSnapshot::Or(
                wire.read_vec(unread, |cur| self.dec_expr(cur, next))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PrefixConditionSnapshot`].
    fn enc_cond(&self, encoded: &mut WireOwnedBytes, cond: &PrefixConditionSnapshot) {
        let wire = &self.primitives.wire;
        match cond {
            PrefixConditionSnapshot::Always => {
                wire.write_tag(encoded, WireTag(0_u8));
            }
            PrefixConditionSnapshot::All(atoms) => {
                wire.write_tag(encoded, WireTag(1_u8));
                wire.write_slice(encoded, atoms, |buf, item| self.enc_atom(buf, item));
            }
            PrefixConditionSnapshot::Tree(expr) => {
                wire.write_tag(encoded, WireTag(2_u8));
                self.enc_expr(encoded, expr);
            }
        }
    }

    /// Write [`FieldConditionSnapshot`].
    fn enc_field(&self, encoded: &mut WireOwnedBytes, field: &FieldConditionSnapshot) {
        match field {
            FieldConditionSnapshot::Positive {
                words,
                matches_empty,
            } => {
                self.primitives.wire.write_tag(encoded, WireTag(0_u8));
                self.enc_words(encoded, words);
                self.primitives
                    .operators
                    .enc_presence(encoded, *matches_empty);
            }
            FieldConditionSnapshot::Negative {
                words,
                matches_empty,
            } => {
                self.primitives.wire.write_tag(encoded, WireTag(1_u8));
                self.enc_words(encoded, words);
                self.primitives
                    .operators
                    .enc_presence(encoded, *matches_empty);
            }
        }
    }

    /// Read [`FieldConditionSnapshot`].
    fn dec_field(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<FieldConditionSnapshot, PackDecodeFault> {
        match self.primitives.wire.read_tag(unread)?.0 {
            0_u8 => Ok(FieldConditionSnapshot::Positive {
                words: self.dec_words(unread)?,
                matches_empty: self.primitives.operators.dec_presence(unread)?,
            }),
            1_u8 => Ok(FieldConditionSnapshot::Negative {
                words: self.dec_words(unread)?,
                matches_empty: self.primitives.operators.dec_presence(unread)?,
            }),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`NodeCheckSnapshot`].
    fn enc_node_check(&self, encoded: &mut WireOwnedBytes, check: &NodeCheckSnapshot) {
        let operators = &self.primitives.operators;
        self.enc_words(encoded, &check.kinds);
        self.enc_cond(encoded, &check.cond);
        self.enc_field(encoded, &check.field_cond);
        operators.enc_presence(encoded, check.flags.must_have_parent);
        operators.enc_presence(encoded, check.flags.reads_base_text);
        operators.enc_presence(encoded, check.flags.needs_text);
        operators.enc_presence(encoded, check.flags.needs_span);
        match check.seed_matcher {
            OptionalSeed::Absent => self.primitives.wire.write_tag(encoded, WireTag(0_u8)),
            OptionalSeed::Matcher(id) => {
                self.primitives.wire.write_tag(encoded, WireTag(1_u8));
                self.primitives.wire.write_u32(encoded, WireU32(id.0));
            }
        }
    }

    /// Read [`NodeCheckSnapshot`].
    fn dec_node_check(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<NodeCheckSnapshot, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let kinds = self.dec_words(unread)?;
        let cond = self.dec_cond(unread)?;
        let field_cond = self.dec_field(unread)?;
        let flags = NodeCheckFlags {
            must_have_parent: operators.dec_presence(unread)?,
            reads_base_text: operators.dec_presence(unread)?,
            needs_text: operators.dec_presence(unread)?,
            needs_span: operators.dec_presence(unread)?,
        };
        let seed_matcher = match self.primitives.wire.read_tag(unread)?.0 {
            0_u8 => OptionalSeed::Absent,
            1_u8 => OptionalSeed::Matcher(MatcherIndex(self.primitives.wire.read_u32(unread)?.0)),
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
    fn enc_check(&self, encoded: &mut WireOwnedBytes, check: &ExistentialCheckSnapshot) {
        let wire = &self.primitives.wire;
        wire.write_u8(encoded, WireU8(check.host_reg.0));
        let pol = match check.check_polarity {
            CheckPolaritySnapshot::Exists => 0_u8,
            CheckPolaritySnapshot::NotExists => 1_u8,
        };
        wire.write_tag(encoded, WireTag(pol));
        self.enc_node_check(encoded, &check.host_check);
        wire.write_slice(encoded, &check.probe_steps, |buf, step| match step {
            ProbeStepSnapshot::ToParent {
                child_field,
                target,
            } => {
                wire.write_tag(buf, WireTag(0_u8));
                self.enc_field(buf, child_field);
                self.enc_node_check(buf, target);
            }
            ProbeStepSnapshot::ToChild { target } => {
                wire.write_tag(buf, WireTag(1_u8));
                self.enc_node_check(buf, target);
            }
            ProbeStepSnapshot::ToSibling {
                self_field,
                ordinal_cmp,
                target,
            } => {
                wire.write_tag(buf, WireTag(2_u8));
                self.enc_field(buf, self_field);
                match ordinal_cmp {
                    OptionalComparator::Absent => {
                        wire.write_tag(buf, WireTag(0_u8));
                    }
                    OptionalComparator::Required(op) => {
                        wire.write_tag(buf, WireTag(1_u8));
                        self.primitives.operators.enc_comparator(buf, *op);
                    }
                }
                self.enc_node_check(buf, target);
            }
            ProbeStepSnapshot::Axis {
                direction,
                domain,
                target,
            } => {
                wire.write_tag(buf, WireTag(3_u8));
                self.enc_axis_dir(buf, *direction);
                self.enc_node_check(buf, domain);
                self.enc_node_check(buf, target);
            }
        });
    }

    /// Read [`ExistentialCheckSnapshot`].
    fn dec_check(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<ExistentialCheckSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        let host_reg = PatternRegIndex(wire.read_u8(unread)?.0);
        let check_polarity = match wire.read_tag(unread)?.0 {
            0_u8 => CheckPolaritySnapshot::Exists,
            1_u8 => CheckPolaritySnapshot::NotExists,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let host_check = self.dec_node_check(unread)?;
        let probe_steps = wire.read_vec(unread, |cur| match wire.read_tag(cur)?.0 {
            0_u8 => Ok(ProbeStepSnapshot::ToParent {
                child_field: self.dec_field(cur)?,
                target: self.dec_node_check(cur)?,
            }),
            1_u8 => Ok(ProbeStepSnapshot::ToChild {
                target: self.dec_node_check(cur)?,
            }),
            2_u8 => {
                let self_field = self.dec_field(cur)?;
                let ordinal_cmp = match wire.read_tag(cur)?.0 {
                    0_u8 => OptionalComparator::Absent,
                    1_u8 => {
                        OptionalComparator::Required(self.primitives.operators.dec_comparator(cur)?)
                    }
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                Ok(ProbeStepSnapshot::ToSibling {
                    self_field,
                    ordinal_cmp,
                    target: self.dec_node_check(cur)?,
                })
            }
            3_u8 => Ok(ProbeStepSnapshot::Axis {
                direction: self.dec_axis_dir(cur)?,
                domain: self.dec_node_check(cur)?,
                target: self.dec_node_check(cur)?,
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
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    I: instrumentation::Instruments,
> PrefixPatternCodec for PrefixPatternCodecService<W, O, I>
{
    type Instruments = I;

    fn enc_words(&self, encoded: &mut WireOwnedBytes, words: &[SnapshotWord]) {
        self.primitives
            .wire
            .write_slice(encoded, words, |buf, word| {
                self.primitives.wire.write_u64(buf, WireU64(word.0));
            });
    }

    fn dec_words(&self, unread: &mut WireBytes<'_>) -> Result<Vec<SnapshotWord>, PackDecodeFault> {
        self.primitives.wire.read_vec(unread, |cur| {
            Ok(SnapshotWord(self.primitives.wire.read_u64(cur)?.0))
        })
    }

    fn enc_node_filter(
        &self,
        encoded: &mut WireOwnedBytes,
        kinds: &[SnapshotWord],
        condition: &PrefixConditionSnapshot,
    ) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_node_filter)).into(),
            || {
                self.enc_words(encoded, kinds);
                self.enc_cond(encoded, condition);
            },
        );
    }

    fn dec_cond(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixConditionSnapshot, PackDecodeFault> {
        match self.primitives.wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixConditionSnapshot::Always),
            1_u8 => Ok(PrefixConditionSnapshot::All(
                self.primitives
                    .wire
                    .read_vec(unread, |cur| self.dec_atom(cur))?,
            )),
            2_u8 => Ok(PrefixConditionSnapshot::Tree(
                self.dec_expr(unread, WireDepth(0_u8))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_tree_pattern(&self, encoded: &mut WireOwnedBytes, pat: &TreePatternSnapshot) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        wire.write_slice(encoded, &pat.reg_nodes, |buf, item| {
            self.enc_node_check(buf, item);
        });
        wire.write_slice(encoded, &pat.axis_specs, |buf, axis| {
            self.enc_axis_dir(buf, axis.axis_dir);
            self.enc_node_check(buf, &axis.domain_check);
            operators.enc_exists_mark(buf, axis.exists_mark);
        });
        wire.write_slice(encoded, &pat.pattern_guards, |buf, guard| match *guard {
            PatternGuardSnapshot::RegNe(lhs, rhs) => {
                wire.write_tag(buf, WireTag(0_u8));
                wire.write_u8(buf, WireU8(lhs.0));
                wire.write_u8(buf, WireU8(rhs.0));
            }
            PatternGuardSnapshot::OrdinalCmp(lhs, rhs, op) => {
                wire.write_tag(buf, WireTag(1_u8));
                wire.write_u8(buf, WireU8(lhs.0));
                wire.write_u8(buf, WireU8(rhs.0));
                operators.enc_comparator(buf, op);
            }
            PatternGuardSnapshot::OrdinalLit(reg, op, lit) => {
                wire.write_tag(buf, WireTag(2_u8));
                wire.write_u8(buf, WireU8(reg.0));
                operators.enc_comparator(buf, op);
                wire.write_u32(buf, WireU32(lit.0));
            }
            PatternGuardSnapshot::ChildCountLit(reg, idx, op, lit) => {
                wire.write_tag(buf, WireTag(3_u8));
                wire.write_u8(buf, WireU8(reg.0));
                wire.write_u8(buf, WireU8(idx.0));
                operators.enc_comparator(buf, op);
                wire.write_i64(buf, WireI64(lit.0));
            }
        });
        wire.write_slice(encoded, &pat.witness_checks, |buf, item| {
            self.enc_check(buf, item);
        });
        wire.write_slice(encoded, &pat.count_specs, |buf, spec| {
            self.enc_node_check(buf, &spec.child_check);
            wire.write_slice(buf, &spec.child_ordinals, |inner, ord| {
                operators.enc_comparator(inner, ord.op);
                wire.write_u32(inner, WireU32(ord.ordinal.0));
            });
        });
        wire.write_slice(encoded, &pat.anchor_plans, |buf, plan| {
            wire.write_u8(buf, WireU8(plan.anchor_reg.0));
            wire.write_slice(buf, &plan.hop_ops, |inner, hop| match *hop {
                HopOpSnapshot::ToParent { from, target } => {
                    wire.write_tag(inner, WireTag(0_u8));
                    wire.write_u8(inner, WireU8(from.0));
                    wire.write_u8(inner, WireU8(target.0));
                }
                HopOpSnapshot::ToChild { from, target } => {
                    wire.write_tag(inner, WireTag(1_u8));
                    wire.write_u8(inner, WireU8(from.0));
                    wire.write_u8(inner, WireU8(target.0));
                }
                HopOpSnapshot::VerifyParent { child, parent } => {
                    wire.write_tag(inner, WireTag(2_u8));
                    wire.write_u8(inner, WireU8(child.0));
                    wire.write_u8(inner, WireU8(parent.0));
                }
                HopOpSnapshot::Axis { from, target, axis } => {
                    wire.write_tag(inner, WireTag(3_u8));
                    wire.write_u8(inner, WireU8(from.0));
                    wire.write_u8(inner, WireU8(target.0));
                    wire.write_u8(inner, WireU8(axis.0));
                }
            });
            wire.write_u8(buf, WireU8(plan.weight.0));
        });
        wire.write_slice(encoded, &pat.emitted_regs, |buf, reg| {
            wire.write_u8(buf, WireU8(reg.0));
        });
        self.enc_words(encoded, &pat.demands.upstream_text_kinds);
        self.enc_words(encoded, &pat.demands.upstream_text_fields);
        self.enc_words(encoded, &pat.demands.rhs_text_kinds);
        self.enc_words(encoded, &pat.demands.rhs_text_fields);
        operators.enc_presence(encoded, pat.demands.upstream_all_spans);
        operators.enc_presence(encoded, pat.demands.rhs_all_spans);
    }

    fn dec_tree_pattern(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<TreePatternSnapshot, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        let reg_nodes = wire.read_vec(unread, |cur| self.dec_node_check(cur))?;
        let axis_specs = wire.read_vec(unread, |cur| {
            Ok(PatternAxisSpecSnapshot {
                axis_dir: self.dec_axis_dir(cur)?,
                domain_check: self.dec_node_check(cur)?,
                exists_mark: operators.dec_exists_mark(cur)?,
            })
        })?;
        let pattern_guards = wire.read_vec(unread, |cur| match wire.read_tag(cur)?.0 {
            0_u8 => Ok(PatternGuardSnapshot::RegNe(
                PatternRegIndex(wire.read_u8(cur)?.0),
                PatternRegIndex(wire.read_u8(cur)?.0),
            )),
            1_u8 => Ok(PatternGuardSnapshot::OrdinalCmp(
                PatternRegIndex(wire.read_u8(cur)?.0),
                PatternRegIndex(wire.read_u8(cur)?.0),
                operators.dec_comparator(cur)?,
            )),
            2_u8 => Ok(PatternGuardSnapshot::OrdinalLit(
                PatternRegIndex(wire.read_u8(cur)?.0),
                operators.dec_comparator(cur)?,
                OrdinalValue(wire.read_u32(cur)?.0),
            )),
            3_u8 => Ok(PatternGuardSnapshot::ChildCountLit(
                PatternRegIndex(wire.read_u8(cur)?.0),
                ChildCountIndex(wire.read_u8(cur)?.0),
                operators.dec_comparator(cur)?,
                SignedCount(wire.read_i64(cur)?.0),
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        })?;
        let witness_checks = wire.read_vec(unread, |cur| self.dec_check(cur))?;
        let count_specs = wire.read_vec(unread, |cur| {
            Ok(ChildCountSpecSnapshot {
                child_check: self.dec_node_check(cur)?,
                child_ordinals: wire.read_vec(cur, |inner| {
                    Ok(ChildOrdinalGuardSnapshot {
                        op: operators.dec_comparator(inner)?,
                        ordinal: OrdinalValue(wire.read_u32(inner)?.0),
                    })
                })?,
            })
        })?;
        let anchor_plans = wire.read_vec(unread, |cur| {
            Ok(AnchorPlanSnapshot {
                anchor_reg: PatternRegIndex(wire.read_u8(cur)?.0),
                hop_ops: wire.read_vec(cur, |inner| match wire.read_tag(inner)?.0 {
                    0_u8 => Ok(HopOpSnapshot::ToParent {
                        from: PatternRegIndex(wire.read_u8(inner)?.0),
                        target: PatternRegIndex(wire.read_u8(inner)?.0),
                    }),
                    1_u8 => Ok(HopOpSnapshot::ToChild {
                        from: PatternRegIndex(wire.read_u8(inner)?.0),
                        target: PatternRegIndex(wire.read_u8(inner)?.0),
                    }),
                    2_u8 => Ok(HopOpSnapshot::VerifyParent {
                        child: PatternRegIndex(wire.read_u8(inner)?.0),
                        parent: PatternRegIndex(wire.read_u8(inner)?.0),
                    }),
                    3_u8 => Ok(HopOpSnapshot::Axis {
                        from: PatternRegIndex(wire.read_u8(inner)?.0),
                        target: PatternRegIndex(wire.read_u8(inner)?.0),
                        axis: AxisIndex(wire.read_u8(inner)?.0),
                    }),
                    _ => Err(PackDecodeFault::InvalidPayload),
                })?,
                weight: BranchWeight(wire.read_u8(cur)?.0),
            })
        })?;
        let emitted_regs =
            wire.read_vec(unread, |cur| Ok(PatternRegIndex(wire.read_u8(cur)?.0)))?;
        let demands = PatternDemandSnapshot {
            upstream_text_kinds: self.dec_words(unread)?,
            upstream_text_fields: self.dec_words(unread)?,
            rhs_text_kinds: self.dec_words(unread)?,
            rhs_text_fields: self.dec_words(unread)?,
            upstream_all_spans: operators.dec_presence(unread)?,
            rhs_all_spans: operators.dec_presence(unread)?,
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
}
