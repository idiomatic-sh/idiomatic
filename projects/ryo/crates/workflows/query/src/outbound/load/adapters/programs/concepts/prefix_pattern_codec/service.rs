//! Direct binary wire encoding and decoding for [`TreePatternSnapshot`] and nested prefix
//! condition/check types.

use super::super::super::types::CodecPrimitives;
use super::super::super::types::PackDecodeFault;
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

use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;

/// Binary wire codec for [`ryo_operators::TreePatternSnapshot`] and nested prefix conditions.
pub(in crate::outbound::load) trait PrefixPatternCodec:
    Send + Sync
{
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write a slice of [`SnapshotWord`]s.
    fn enc_words(&self, writer: &mut WireWriter, words: &[SnapshotWord]);
    /// Read a vector of [`SnapshotWord`]s.
    fn dec_words(&self, reader: &mut WireReader<'_>) -> Result<Vec<SnapshotWord>, PackDecodeFault>;
    /// Condition writer for the single-node matcher variant.
    fn enc_node_filter(
        &self,
        writer: &mut WireWriter,
        kinds: &[SnapshotWord],
        condition: &PrefixConditionSnapshot,
    );
    /// Read [`PrefixConditionSnapshot`].
    fn dec_cond(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<PrefixConditionSnapshot, PackDecodeFault>;
    /// Write [`TreePatternSnapshot`].
    fn enc_tree_pattern(&self, writer: &mut WireWriter, pat: &TreePatternSnapshot);
    /// Read [`TreePatternSnapshot`].
    fn dec_tree_pattern(
        &self,
        reader: &mut WireReader<'_>,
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
    fn enc_axis_dir(&self, writer: &mut WireWriter, dir: AxisPatternDirSnapshot) {
        let tag = match dir {
            AxisPatternDirSnapshot::Parent => 0_u8,
            AxisPatternDirSnapshot::Child => 1_u8,
            AxisPatternDirSnapshot::Ancestor => 2_u8,
            AxisPatternDirSnapshot::NearestAncestor => 3_u8,
            AxisPatternDirSnapshot::NextSibling => 4_u8,
            AxisPatternDirSnapshot::PreviousSibling => 5_u8,
            AxisPatternDirSnapshot::Descendant => 6_u8,
        };
        self.primitives.wire.write_tag(writer, WireTag(tag));
    }

    /// Read [`AxisPatternDirSnapshot`].
    fn dec_axis_dir(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<AxisPatternDirSnapshot, PackDecodeFault> {
        match self.primitives.wire.read_tag(reader)?.0 {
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
    fn enc_atom(&self, writer: &mut WireWriter, atom: &PrefixAtomSnapshot) {
        let wire = &self.primitives.wire;
        match atom {
            PrefixAtomSnapshot::Text(id) => {
                wire.write_tag(writer, WireTag(0_u8));
                wire.write_u32(writer, WireU32(id.0));
            }
            PrefixAtomSnapshot::NotText(id) => {
                wire.write_tag(writer, WireTag(1_u8));
                wire.write_u32(writer, WireU32(id.0));
            }
            PrefixAtomSnapshot::SpanRegex(id) => {
                wire.write_tag(writer, WireTag(2_u8));
                wire.write_u32(writer, WireU32(id.0));
            }
            PrefixAtomSnapshot::KindEq(word) => {
                wire.write_tag(writer, WireTag(3_u8));
                wire.write_u64(writer, WireU64(word.0));
            }
            PrefixAtomSnapshot::KindNe(word) => {
                wire.write_tag(writer, WireTag(4_u8));
                wire.write_u64(writer, WireU64(word.0));
            }
            PrefixAtomSnapshot::KindIn(words) => {
                wire.write_tag(writer, WireTag(5_u8));
                self.enc_words(writer, words);
            }
            PrefixAtomSnapshot::KindNotIn(words) => {
                wire.write_tag(writer, WireTag(6_u8));
                self.enc_words(writer, words);
            }
        }
    }

    /// Read [`PrefixAtomSnapshot`].
    fn dec_atom(&self, reader: &mut WireReader<'_>) -> Result<PrefixAtomSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        match wire.read_tag(reader)?.0 {
            0_u8 => Ok(PrefixAtomSnapshot::Text(PredicateIndex(
                wire.read_u32(reader)?.0,
            ))),
            1_u8 => Ok(PrefixAtomSnapshot::NotText(PredicateIndex(
                wire.read_u32(reader)?.0,
            ))),
            2_u8 => Ok(PrefixAtomSnapshot::SpanRegex(PredicateIndex(
                wire.read_u32(reader)?.0,
            ))),
            3_u8 => Ok(PrefixAtomSnapshot::KindEq(SnapshotWord(
                wire.read_u64(reader)?.0,
            ))),
            4_u8 => Ok(PrefixAtomSnapshot::KindNe(SnapshotWord(
                wire.read_u64(reader)?.0,
            ))),
            5_u8 => Ok(PrefixAtomSnapshot::KindIn(self.dec_words(reader)?)),
            6_u8 => Ok(PrefixAtomSnapshot::KindNotIn(self.dec_words(reader)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PrefixExprSnapshot`].
    fn enc_expr(&self, writer: &mut WireWriter, expr: &PrefixExprSnapshot) {
        let wire = &self.primitives.wire;
        match expr {
            PrefixExprSnapshot::Atom(atom) => {
                wire.write_tag(writer, WireTag(0_u8));
                self.enc_atom(writer, atom);
            }
            PrefixExprSnapshot::Not(inner) => {
                wire.write_tag(writer, WireTag(1_u8));
                self.enc_expr(writer, inner);
            }
            PrefixExprSnapshot::And(items) => {
                wire.write_tag(writer, WireTag(2_u8));
                wire.write_slice(writer, items, |buf, item| self.enc_expr(buf, item));
            }
            PrefixExprSnapshot::Or(items) => {
                wire.write_tag(writer, WireTag(3_u8));
                wire.write_slice(writer, items, |buf, item| self.enc_expr(buf, item));
            }
        }
    }

    /// Read [`PrefixExprSnapshot`] with bounded nesting depth.
    fn dec_expr(
        &self,
        reader: &mut WireReader<'_>,
        depth: WireDepth,
    ) -> Result<PrefixExprSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        let next = wire.descend_depth(depth)?;
        match wire.read_tag(reader)?.0 {
            0_u8 => Ok(PrefixExprSnapshot::Atom(self.dec_atom(reader)?)),
            1_u8 => Ok(PrefixExprSnapshot::Not(Box::new(
                self.dec_expr(reader, next)?,
            ))),
            2_u8 => Ok(PrefixExprSnapshot::And(
                wire.read_vec(reader, |cur| self.dec_expr(cur, next))?,
            )),
            3_u8 => Ok(PrefixExprSnapshot::Or(
                wire.read_vec(reader, |cur| self.dec_expr(cur, next))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PrefixConditionSnapshot`].
    fn enc_cond(&self, writer: &mut WireWriter, cond: &PrefixConditionSnapshot) {
        let wire = &self.primitives.wire;
        match cond {
            PrefixConditionSnapshot::Always => {
                wire.write_tag(writer, WireTag(0_u8));
            }
            PrefixConditionSnapshot::All(atoms) => {
                wire.write_tag(writer, WireTag(1_u8));
                wire.write_slice(writer, atoms, |buf, item| self.enc_atom(buf, item));
            }
            PrefixConditionSnapshot::Tree(expr) => {
                wire.write_tag(writer, WireTag(2_u8));
                self.enc_expr(writer, expr);
            }
        }
    }

    /// Write [`FieldConditionSnapshot`].
    fn enc_field(&self, writer: &mut WireWriter, field: &FieldConditionSnapshot) {
        match field {
            FieldConditionSnapshot::Positive {
                words,
                matches_empty,
            } => {
                self.primitives.wire.write_tag(writer, WireTag(0_u8));
                self.enc_words(writer, words);
                self.primitives
                    .operators
                    .enc_presence(writer, *matches_empty);
            }
            FieldConditionSnapshot::Negative {
                words,
                matches_empty,
            } => {
                self.primitives.wire.write_tag(writer, WireTag(1_u8));
                self.enc_words(writer, words);
                self.primitives
                    .operators
                    .enc_presence(writer, *matches_empty);
            }
        }
    }

    /// Read [`FieldConditionSnapshot`].
    fn dec_field(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<FieldConditionSnapshot, PackDecodeFault> {
        match self.primitives.wire.read_tag(reader)?.0 {
            0_u8 => Ok(FieldConditionSnapshot::Positive {
                words: self.dec_words(reader)?,
                matches_empty: self.primitives.operators.dec_presence(reader)?,
            }),
            1_u8 => Ok(FieldConditionSnapshot::Negative {
                words: self.dec_words(reader)?,
                matches_empty: self.primitives.operators.dec_presence(reader)?,
            }),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`NodeCheckSnapshot`].
    fn enc_node_check(&self, writer: &mut WireWriter, check: &NodeCheckSnapshot) {
        let operators = &self.primitives.operators;
        self.enc_words(writer, &check.kinds);
        self.enc_cond(writer, &check.cond);
        self.enc_field(writer, &check.field_cond);
        operators.enc_presence(writer, check.flags.must_have_parent);
        operators.enc_presence(writer, check.flags.reads_base_text);
        operators.enc_presence(writer, check.flags.needs_text);
        operators.enc_presence(writer, check.flags.needs_span);
        match check.seed_matcher {
            OptionalSeed::Absent => self.primitives.wire.write_tag(writer, WireTag(0_u8)),
            OptionalSeed::Matcher(id) => {
                self.primitives.wire.write_tag(writer, WireTag(1_u8));
                self.primitives.wire.write_u32(writer, WireU32(id.0));
            }
        }
    }

    /// Read [`NodeCheckSnapshot`].
    fn dec_node_check(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<NodeCheckSnapshot, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let kinds = self.dec_words(reader)?;
        let cond = self.dec_cond(reader)?;
        let field_cond = self.dec_field(reader)?;
        let flags = NodeCheckFlags {
            must_have_parent: operators.dec_presence(reader)?,
            reads_base_text: operators.dec_presence(reader)?,
            needs_text: operators.dec_presence(reader)?,
            needs_span: operators.dec_presence(reader)?,
        };
        let seed_matcher = match self.primitives.wire.read_tag(reader)?.0 {
            0_u8 => OptionalSeed::Absent,
            1_u8 => OptionalSeed::Matcher(MatcherIndex(self.primitives.wire.read_u32(reader)?.0)),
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
    fn enc_check(&self, writer: &mut WireWriter, check: &ExistentialCheckSnapshot) {
        let wire = &self.primitives.wire;
        wire.write_u8(writer, WireU8(check.host_reg.0));
        let pol = match check.check_polarity {
            CheckPolaritySnapshot::Exists => 0_u8,
            CheckPolaritySnapshot::NotExists => 1_u8,
        };
        wire.write_tag(writer, WireTag(pol));
        self.enc_node_check(writer, &check.host_check);
        wire.write_slice(writer, &check.probe_steps, |buf, step| match step {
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
        reader: &mut WireReader<'_>,
    ) -> Result<ExistentialCheckSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        let host_reg = PatternRegIndex(wire.read_u8(reader)?.0);
        let check_polarity = match wire.read_tag(reader)?.0 {
            0_u8 => CheckPolaritySnapshot::Exists,
            1_u8 => CheckPolaritySnapshot::NotExists,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let host_check = self.dec_node_check(reader)?;
        let probe_steps = wire.read_vec(reader, |cur| match wire.read_tag(cur)?.0 {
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

    fn enc_words(&self, writer: &mut WireWriter, words: &[SnapshotWord]) {
        self.primitives
            .wire
            .write_slice(writer, words, |buf, word| {
                self.primitives.wire.write_u64(buf, WireU64(word.0));
            });
    }

    fn dec_words(&self, reader: &mut WireReader<'_>) -> Result<Vec<SnapshotWord>, PackDecodeFault> {
        self.primitives.wire.read_vec(reader, |cur| {
            Ok(SnapshotWord(self.primitives.wire.read_u64(cur)?.0))
        })
    }

    fn enc_node_filter(
        &self,
        writer: &mut WireWriter,
        kinds: &[SnapshotWord],
        condition: &PrefixConditionSnapshot,
    ) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_node_filter)).into(),
            || {
                self.enc_words(writer, kinds);
                self.enc_cond(writer, condition);
            },
        );
    }

    fn dec_cond(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<PrefixConditionSnapshot, PackDecodeFault> {
        match self.primitives.wire.read_tag(reader)?.0 {
            0_u8 => Ok(PrefixConditionSnapshot::Always),
            1_u8 => Ok(PrefixConditionSnapshot::All(
                self.primitives
                    .wire
                    .read_vec(reader, |cur| self.dec_atom(cur))?,
            )),
            2_u8 => Ok(PrefixConditionSnapshot::Tree(
                self.dec_expr(reader, WireDepth(0_u8))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_tree_pattern(&self, writer: &mut WireWriter, pat: &TreePatternSnapshot) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        wire.write_slice(writer, &pat.reg_nodes, |buf, item| {
            self.enc_node_check(buf, item);
        });
        wire.write_slice(writer, &pat.axis_specs, |buf, axis| {
            self.enc_axis_dir(buf, axis.axis_dir);
            self.enc_node_check(buf, &axis.domain_check);
            operators.enc_exists_mark(buf, axis.exists_mark);
        });
        wire.write_slice(writer, &pat.pattern_guards, |buf, guard| match *guard {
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
        wire.write_slice(writer, &pat.witness_checks, |buf, item| {
            self.enc_check(buf, item);
        });
        wire.write_slice(writer, &pat.count_specs, |buf, spec| {
            self.enc_node_check(buf, &spec.child_check);
            wire.write_slice(buf, &spec.child_ordinals, |inner, ord| {
                operators.enc_comparator(inner, ord.op);
                wire.write_u32(inner, WireU32(ord.ordinal.0));
            });
        });
        wire.write_slice(writer, &pat.anchor_plans, |buf, plan| {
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
        wire.write_slice(writer, &pat.emitted_regs, |buf, reg| {
            wire.write_u8(buf, WireU8(reg.0));
        });
        self.enc_words(writer, &pat.demands.upstream_text_kinds);
        self.enc_words(writer, &pat.demands.upstream_text_fields);
        self.enc_words(writer, &pat.demands.rhs_text_kinds);
        self.enc_words(writer, &pat.demands.rhs_text_fields);
        operators.enc_presence(writer, pat.demands.upstream_all_spans);
        operators.enc_presence(writer, pat.demands.rhs_all_spans);
    }

    fn dec_tree_pattern(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<TreePatternSnapshot, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        let reg_nodes = wire.read_vec(reader, |cur| self.dec_node_check(cur))?;
        let axis_specs = wire.read_vec(reader, |cur| {
            Ok(PatternAxisSpecSnapshot {
                axis_dir: self.dec_axis_dir(cur)?,
                domain_check: self.dec_node_check(cur)?,
                exists_mark: operators.dec_exists_mark(cur)?,
            })
        })?;
        let pattern_guards = wire.read_vec(reader, |cur| match wire.read_tag(cur)?.0 {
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
        let witness_checks = wire.read_vec(reader, |cur| self.dec_check(cur))?;
        let count_specs = wire.read_vec(reader, |cur| {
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
        let anchor_plans = wire.read_vec(reader, |cur| {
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
            wire.read_vec(reader, |cur| Ok(PatternRegIndex(wire.read_u8(cur)?.0)))?;
        let demands = PatternDemandSnapshot {
            upstream_text_kinds: self.dec_words(reader)?,
            upstream_text_fields: self.dec_words(reader)?,
            rhs_text_kinds: self.dec_words(reader)?,
            rhs_text_fields: self.dec_words(reader)?,
            upstream_all_spans: operators.dec_presence(reader)?,
            rhs_all_spans: operators.dec_presence(reader)?,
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
