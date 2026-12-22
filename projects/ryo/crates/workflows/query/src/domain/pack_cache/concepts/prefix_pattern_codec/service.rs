//! Direct binary wire encoding and decoding for [`TreePatternSnapshot`] and nested prefix
//! condition/check types.

use super::super::super::types::PackDecodeFault;
use super::super::operator_codec::interface::OperatorCodecServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireI64, WireLen, WireOwnedBytes, WireTag, WireU8, WireU32, WireU64,
};
use super::interface::PrefixPatternCodecServicePort;
use crate::domain::pack_cache::types::DecodedSnapshotWords;
use instrumentation::Instruments;
use ryo_operators::snapshot::schema::{
    AnchorPlanSnapshot, AxisIndex, AxisPatternDirSnapshot, BranchWeight, CheckPolaritySnapshot,
    ChildCountIndex, ChildCountSpecSnapshot, ChildOrdinalGuardSnapshot, ExistentialCheckSnapshot,
    FieldConditionSnapshot, HopOpSnapshot, MatcherIndex, NodeCheckFlags, NodeCheckSnapshot,
    OptionalComparator, OptionalSeed, OrdinalValue, PatternAxisSpecSnapshot, PatternDemandSnapshot,
    PatternGuardSnapshot, PatternRegIndex, PredicateIndex, PrefixAtomSnapshot,
    PrefixConditionSnapshot, PrefixExprSnapshot, ProbeStepSnapshot, SignedCount, SnapshotWord,
    TreePatternSnapshot,
};

/// [`PrefixPatternCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct PrefixPatternCodecService<I, PrefixPatternWireFormat> {
    /// Recorder supplied by the composition root.
    instruments: I,
    /// Wire format.
    format: PrefixPatternWireFormat,
}
/// Wire format.
#[derive(Clone)]
pub(super) struct PrefixPatternWireFormat<W, O> {
    /// Binary representation and checked cursor operations.
    pattern_wire: W,
    /// Primitive operator values in the same binary format.
    operators: O,
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    I: Instruments,
> PrefixPatternCodecService<I, PrefixPatternWireFormat<W, O>>
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(wire: W, operators: O, instruments: I) -> Self {
        Self {
            instruments,
            format: PrefixPatternWireFormat {
                pattern_wire: wire,
                operators,
            },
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
        self.format.pattern_wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`AxisPatternDirSnapshot`].
    fn dec_axis_dir(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<AxisPatternDirSnapshot, PackDecodeFault> {
        match self.format.pattern_wire.read_tag(unread)?.0 {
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
        let pattern_wire = &self.format.pattern_wire;
        match atom {
            PrefixAtomSnapshot::Text(id) => {
                pattern_wire.write_tag(encoded, WireTag(0_u8));
                pattern_wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixAtomSnapshot::NotText(id) => {
                pattern_wire.write_tag(encoded, WireTag(1_u8));
                pattern_wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixAtomSnapshot::SpanRegex(id) => {
                pattern_wire.write_tag(encoded, WireTag(2_u8));
                pattern_wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixAtomSnapshot::KindEq(word) => {
                pattern_wire.write_tag(encoded, WireTag(3_u8));
                pattern_wire.write_u64(encoded, WireU64(word.0));
            }
            PrefixAtomSnapshot::KindNe(word) => {
                pattern_wire.write_tag(encoded, WireTag(4_u8));
                pattern_wire.write_u64(encoded, WireU64(word.0));
            }
            PrefixAtomSnapshot::KindIn(words) => {
                pattern_wire.write_tag(encoded, WireTag(5_u8));
                self.enc_words(encoded, words);
            }
            PrefixAtomSnapshot::KindNotIn(words) => {
                pattern_wire.write_tag(encoded, WireTag(6_u8));
                self.enc_words(encoded, words);
            }
        }
    }

    /// Read [`PrefixAtomSnapshot`].
    fn dec_atom(&self, unread: &mut WireBytes<'_>) -> Result<PrefixAtomSnapshot, PackDecodeFault> {
        let pattern_wire = &self.format.pattern_wire;
        match pattern_wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixAtomSnapshot::Text(PredicateIndex(
                pattern_wire.read_u32(unread)?.0,
            ))),
            1_u8 => Ok(PrefixAtomSnapshot::NotText(PredicateIndex(
                pattern_wire.read_u32(unread)?.0,
            ))),
            2_u8 => Ok(PrefixAtomSnapshot::SpanRegex(PredicateIndex(
                pattern_wire.read_u32(unread)?.0,
            ))),
            3_u8 => Ok(PrefixAtomSnapshot::KindEq(SnapshotWord(
                pattern_wire.read_u64(unread)?.0,
            ))),
            4_u8 => Ok(PrefixAtomSnapshot::KindNe(SnapshotWord(
                pattern_wire.read_u64(unread)?.0,
            ))),
            5_u8 => Ok(PrefixAtomSnapshot::KindIn(self.dec_words(unread)?.0)),
            6_u8 => Ok(PrefixAtomSnapshot::KindNotIn(self.dec_words(unread)?.0)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PrefixExprSnapshot`].
    fn enc_expr(&self, encoded: &mut WireOwnedBytes, expr: &PrefixExprSnapshot) {
        let pattern_wire = &self.format.pattern_wire;
        match expr {
            PrefixExprSnapshot::Atom(atom) => {
                pattern_wire.write_tag(encoded, WireTag(0_u8));
                self.enc_atom(encoded, atom);
            }
            PrefixExprSnapshot::Not(inner) => {
                pattern_wire.write_tag(encoded, WireTag(1_u8));
                self.enc_expr(encoded, inner);
            }
            PrefixExprSnapshot::And(items) => {
                pattern_wire.write_tag(encoded, WireTag(2_u8));
                pattern_wire.write_len(encoded, WireLen(items.len()));
                for item in items {
                    self.enc_expr(encoded, item);
                }
            }
            PrefixExprSnapshot::Or(items) => {
                pattern_wire.write_tag(encoded, WireTag(3_u8));
                pattern_wire.write_len(encoded, WireLen(items.len()));
                for item in items {
                    self.enc_expr(encoded, item);
                }
            }
        }
    }

    /// Read [`PrefixExprSnapshot`] with bounded nesting depth.
    fn dec_expr(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<PrefixExprSnapshot, PackDecodeFault> {
        let pattern_wire = &self.format.pattern_wire;
        let next = pattern_wire.descend_depth(depth)?;
        match pattern_wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixExprSnapshot::Atom(self.dec_atom(unread)?)),
            1_u8 => Ok(PrefixExprSnapshot::Not(Box::new(
                self.dec_expr(unread, next)?,
            ))),
            2_u8 => {
                let header = pattern_wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    items.push(self.dec_expr(unread, next)?);
                }
                Ok(PrefixExprSnapshot::And(items))
            }
            3_u8 => {
                let header = pattern_wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    items.push(self.dec_expr(unread, next)?);
                }
                Ok(PrefixExprSnapshot::Or(items))
            }
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PrefixConditionSnapshot`].
    fn enc_cond(&self, encoded: &mut WireOwnedBytes, cond: &PrefixConditionSnapshot) {
        let pattern_wire = &self.format.pattern_wire;
        match cond {
            PrefixConditionSnapshot::Always => {
                pattern_wire.write_tag(encoded, WireTag(0_u8));
            }
            PrefixConditionSnapshot::All(atoms) => {
                pattern_wire.write_tag(encoded, WireTag(1_u8));
                pattern_wire.write_len(encoded, WireLen(atoms.len()));
                for item in atoms {
                    self.enc_atom(encoded, item);
                }
            }
            PrefixConditionSnapshot::Tree(expr) => {
                pattern_wire.write_tag(encoded, WireTag(2_u8));
                self.enc_expr(encoded, expr);
            }
        }
    }

    /// Write [`FieldConditionSnapshot`].
    fn enc_field(&self, encoded: &mut WireOwnedBytes, field: &FieldConditionSnapshot) {
        let operators = &self.format.operators;
        let pattern_wire = &self.format.pattern_wire;
        match field {
            FieldConditionSnapshot::Positive {
                words,
                matches_empty,
            } => {
                pattern_wire.write_tag(encoded, WireTag(0_u8));
                self.enc_words(encoded, words);
                operators.enc_presence(encoded, *matches_empty);
            }
            FieldConditionSnapshot::Negative {
                words,
                matches_empty,
            } => {
                pattern_wire.write_tag(encoded, WireTag(1_u8));
                self.enc_words(encoded, words);
                operators.enc_presence(encoded, *matches_empty);
            }
        }
    }

    /// Read [`FieldConditionSnapshot`].
    fn dec_field(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<FieldConditionSnapshot, PackDecodeFault> {
        let operators = &self.format.operators;
        match self.format.pattern_wire.read_tag(unread)?.0 {
            0_u8 => Ok(FieldConditionSnapshot::Positive {
                words: self.dec_words(unread)?.0,
                matches_empty: operators.dec_presence(unread)?,
            }),
            1_u8 => Ok(FieldConditionSnapshot::Negative {
                words: self.dec_words(unread)?.0,
                matches_empty: operators.dec_presence(unread)?,
            }),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`NodeCheckSnapshot`].
    fn enc_node_check(&self, encoded: &mut WireOwnedBytes, check: &NodeCheckSnapshot) {
        let operators = &self.format.operators;
        let pattern_wire = &self.format.pattern_wire;
        self.enc_words(encoded, &check.kinds);
        self.enc_cond(encoded, &check.cond);
        self.enc_field(encoded, &check.field_cond);
        operators.enc_presence(encoded, check.flags.must_have_parent);
        operators.enc_presence(encoded, check.flags.reads_base_text);
        operators.enc_presence(encoded, check.flags.needs_text);
        operators.enc_presence(encoded, check.flags.needs_span);
        match check.seed_matcher {
            OptionalSeed::Absent => pattern_wire.write_tag(encoded, WireTag(0_u8)),
            OptionalSeed::Matcher(id) => {
                pattern_wire.write_tag(encoded, WireTag(1_u8));
                pattern_wire.write_u32(encoded, WireU32(id.0));
            }
        }
    }

    /// Read [`NodeCheckSnapshot`].
    fn dec_node_check(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<NodeCheckSnapshot, PackDecodeFault> {
        let operators = &self.format.operators;
        let pattern_wire = &self.format.pattern_wire;
        let kinds = self.dec_words(unread)?.0;
        let cond = self.dec_cond(unread)?;
        let field_cond = self.dec_field(unread)?;
        let flags = NodeCheckFlags {
            must_have_parent: operators.dec_presence(unread)?,
            reads_base_text: operators.dec_presence(unread)?,
            needs_text: operators.dec_presence(unread)?,
            needs_span: operators.dec_presence(unread)?,
        };
        let seed_matcher = match pattern_wire.read_tag(unread)?.0 {
            0_u8 => OptionalSeed::Absent,
            1_u8 => OptionalSeed::Matcher(MatcherIndex(pattern_wire.read_u32(unread)?.0)),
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
        let pattern_wire = &self.format.pattern_wire;
        pattern_wire.write_u8(encoded, WireU8(check.host_reg.0));
        let pol = match check.check_polarity {
            CheckPolaritySnapshot::Exists => 0_u8,
            CheckPolaritySnapshot::NotExists => 1_u8,
        };
        pattern_wire.write_tag(encoded, WireTag(pol));
        self.enc_node_check(encoded, &check.host_check);
        pattern_wire.write_len(encoded, WireLen(check.probe_steps.len()));
        for step in &check.probe_steps {
            match step {
                ProbeStepSnapshot::ToParent {
                    child_field,
                    target,
                } => {
                    pattern_wire.write_tag(encoded, WireTag(0_u8));
                    self.enc_field(encoded, child_field);
                    self.enc_node_check(encoded, target);
                }
                ProbeStepSnapshot::ToChild { target } => {
                    pattern_wire.write_tag(encoded, WireTag(1_u8));
                    self.enc_node_check(encoded, target);
                }
                ProbeStepSnapshot::ToSibling {
                    self_field,
                    ordinal_cmp,
                    target,
                } => {
                    pattern_wire.write_tag(encoded, WireTag(2_u8));
                    self.enc_field(encoded, self_field);
                    match ordinal_cmp {
                        OptionalComparator::Absent => {
                            pattern_wire.write_tag(encoded, WireTag(0_u8));
                        }
                        OptionalComparator::Required(op) => {
                            pattern_wire.write_tag(encoded, WireTag(1_u8));
                            self.format.operators.enc_comparator(encoded, *op);
                        }
                    }
                    self.enc_node_check(encoded, target);
                }
                ProbeStepSnapshot::Axis {
                    direction,
                    domain,
                    target,
                } => {
                    pattern_wire.write_tag(encoded, WireTag(3_u8));
                    self.enc_axis_dir(encoded, *direction);
                    self.enc_node_check(encoded, domain);
                    self.enc_node_check(encoded, target);
                }
            }
        }
    }

    /// Read [`ExistentialCheckSnapshot`].
    fn dec_check(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<ExistentialCheckSnapshot, PackDecodeFault> {
        let pattern_wire = &self.format.pattern_wire;
        let host_reg = PatternRegIndex(pattern_wire.read_u8(unread)?.0);
        let check_polarity = match pattern_wire.read_tag(unread)?.0 {
            0_u8 => CheckPolaritySnapshot::Exists,
            1_u8 => CheckPolaritySnapshot::NotExists,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let host_check = self.dec_node_check(unread)?;
        let header = pattern_wire.read_vec_header(unread)?;
        let mut probe_steps = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            let step = match pattern_wire.read_tag(unread)?.0 {
                0_u8 => ProbeStepSnapshot::ToParent {
                    child_field: self.dec_field(unread)?,
                    target: self.dec_node_check(unread)?,
                },
                1_u8 => ProbeStepSnapshot::ToChild {
                    target: self.dec_node_check(unread)?,
                },
                2_u8 => {
                    let self_field = self.dec_field(unread)?;
                    let ordinal_cmp = match pattern_wire.read_tag(unread)?.0 {
                        0_u8 => OptionalComparator::Absent,
                        1_u8 => OptionalComparator::Required(
                            self.format.operators.dec_comparator(unread)?,
                        ),
                        _ => return Err(PackDecodeFault::InvalidPayload),
                    };
                    ProbeStepSnapshot::ToSibling {
                        self_field,
                        ordinal_cmp,
                        target: self.dec_node_check(unread)?,
                    }
                }
                3_u8 => ProbeStepSnapshot::Axis {
                    direction: self.dec_axis_dir(unread)?,
                    domain: self.dec_node_check(unread)?,
                    target: self.dec_node_check(unread)?,
                },
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            probe_steps.push(step);
        }
        Ok(ExistentialCheckSnapshot {
            host_reg,
            check_polarity,
            host_check,
            probe_steps,
        })
    }

    /// Write one [`PatternGuardSnapshot`].
    fn enc_pattern_guard(&self, encoded: &mut WireOwnedBytes, guard: PatternGuardSnapshot) {
        let operators = &self.format.operators;
        let pattern_wire = &self.format.pattern_wire;
        match guard {
            PatternGuardSnapshot::RegNe(lhs, rhs) => {
                pattern_wire.write_tag(encoded, WireTag(0_u8));
                pattern_wire.write_u8(encoded, WireU8(lhs.0));
                pattern_wire.write_u8(encoded, WireU8(rhs.0));
            }
            PatternGuardSnapshot::OrdinalCmp(lhs, rhs, op) => {
                pattern_wire.write_tag(encoded, WireTag(1_u8));
                pattern_wire.write_u8(encoded, WireU8(lhs.0));
                pattern_wire.write_u8(encoded, WireU8(rhs.0));
                operators.enc_comparator(encoded, op);
            }
            PatternGuardSnapshot::OrdinalLit(reg, op, lit) => {
                pattern_wire.write_tag(encoded, WireTag(2_u8));
                pattern_wire.write_u8(encoded, WireU8(reg.0));
                operators.enc_comparator(encoded, op);
                pattern_wire.write_u32(encoded, WireU32(lit.0));
            }
            PatternGuardSnapshot::ChildCountLit(reg, idx, op, lit) => {
                pattern_wire.write_tag(encoded, WireTag(3_u8));
                pattern_wire.write_u8(encoded, WireU8(reg.0));
                pattern_wire.write_u8(encoded, WireU8(idx.0));
                operators.enc_comparator(encoded, op);
                pattern_wire.write_i64(encoded, WireI64(lit.0));
            }
        }
    }

    /// Write one [`HopOpSnapshot`].
    fn enc_hop_op(&self, encoded: &mut WireOwnedBytes, hop: HopOpSnapshot) {
        let pattern_wire = &self.format.pattern_wire;
        match hop {
            HopOpSnapshot::ToParent { from, target } => {
                pattern_wire.write_tag(encoded, WireTag(0_u8));
                pattern_wire.write_u8(encoded, WireU8(from.0));
                pattern_wire.write_u8(encoded, WireU8(target.0));
            }
            HopOpSnapshot::ToChild { from, target } => {
                pattern_wire.write_tag(encoded, WireTag(1_u8));
                pattern_wire.write_u8(encoded, WireU8(from.0));
                pattern_wire.write_u8(encoded, WireU8(target.0));
            }
            HopOpSnapshot::VerifyParent { child, parent } => {
                pattern_wire.write_tag(encoded, WireTag(2_u8));
                pattern_wire.write_u8(encoded, WireU8(child.0));
                pattern_wire.write_u8(encoded, WireU8(parent.0));
            }
            HopOpSnapshot::Axis { from, target, axis } => {
                pattern_wire.write_tag(encoded, WireTag(3_u8));
                pattern_wire.write_u8(encoded, WireU8(from.0));
                pattern_wire.write_u8(encoded, WireU8(target.0));
                pattern_wire.write_u8(encoded, WireU8(axis.0));
            }
        }
    }

    /// Read one [`PatternGuardSnapshot`].
    fn dec_pattern_guard(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PatternGuardSnapshot, PackDecodeFault> {
        let operators = &self.format.operators;
        let pattern_wire = &self.format.pattern_wire;
        match pattern_wire.read_tag(unread)?.0 {
            0_u8 => Ok(PatternGuardSnapshot::RegNe(
                PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                PatternRegIndex(pattern_wire.read_u8(unread)?.0),
            )),
            1_u8 => Ok(PatternGuardSnapshot::OrdinalCmp(
                PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                operators.dec_comparator(unread)?,
            )),
            2_u8 => Ok(PatternGuardSnapshot::OrdinalLit(
                PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                operators.dec_comparator(unread)?,
                OrdinalValue(pattern_wire.read_u32(unread)?.0),
            )),
            3_u8 => Ok(PatternGuardSnapshot::ChildCountLit(
                PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                ChildCountIndex(pattern_wire.read_u8(unread)?.0),
                operators.dec_comparator(unread)?,
                SignedCount(pattern_wire.read_i64(unread)?.0),
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Read one [`HopOpSnapshot`].
    fn dec_hop_op(&self, unread: &mut WireBytes<'_>) -> Result<HopOpSnapshot, PackDecodeFault> {
        let pattern_wire = &self.format.pattern_wire;
        match pattern_wire.read_tag(unread)?.0 {
            0_u8 => Ok(HopOpSnapshot::ToParent {
                from: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                target: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
            }),
            1_u8 => Ok(HopOpSnapshot::ToChild {
                from: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                target: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
            }),
            2_u8 => Ok(HopOpSnapshot::VerifyParent {
                child: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                parent: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
            }),
            3_u8 => Ok(HopOpSnapshot::Axis {
                from: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                target: PatternRegIndex(pattern_wire.read_u8(unread)?.0),
                axis: AxisIndex(pattern_wire.read_u8(unread)?.0),
            }),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    I: Instruments,
> PrefixPatternCodecServicePort for PrefixPatternCodecService<I, PrefixPatternWireFormat<W, O>>
{
    type Instruments = I;

    fn enc_words(&self, encoded: &mut WireOwnedBytes, words: &[SnapshotWord]) {
        let pattern_wire = &self.format.pattern_wire;
        pattern_wire.write_len(encoded, WireLen(words.len()));
        for word in words {
            pattern_wire.write_u64(encoded, WireU64(word.0));
        }
    }

    fn dec_words(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<DecodedSnapshotWords, PackDecodeFault> {
        let pattern_wire = &self.format.pattern_wire;
        let header = pattern_wire.read_vec_header(unread)?;
        let mut words = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            words.push(SnapshotWord(pattern_wire.read_u64(unread)?.0));
        }
        Ok(DecodedSnapshotWords(words))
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
        let pattern_wire = &self.format.pattern_wire;
        match pattern_wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixConditionSnapshot::Always),
            1_u8 => {
                let header = pattern_wire.read_vec_header(unread)?;
                let mut atoms = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    atoms.push(self.dec_atom(unread)?);
                }
                Ok(PrefixConditionSnapshot::All(atoms))
            }
            2_u8 => Ok(PrefixConditionSnapshot::Tree(
                self.dec_expr(unread, WireDepth(0_u8))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_tree_pattern(&self, encoded: &mut WireOwnedBytes, pat: &TreePatternSnapshot) {
        let operators = &self.format.operators;
        let pattern_wire = &self.format.pattern_wire;
        pattern_wire.write_len(encoded, WireLen(pat.reg_nodes.len()));
        for item in &pat.reg_nodes {
            self.enc_node_check(encoded, item);
        }
        pattern_wire.write_len(encoded, WireLen(pat.axis_specs.len()));
        for axis in &pat.axis_specs {
            self.enc_axis_dir(encoded, axis.axis_dir);
            self.enc_node_check(encoded, &axis.domain_check);
            operators.enc_exists_mark(encoded, axis.exists_mark);
        }
        pattern_wire.write_len(encoded, WireLen(pat.pattern_guards.len()));
        for &guard in &pat.pattern_guards {
            self.enc_pattern_guard(encoded, guard);
        }
        pattern_wire.write_len(encoded, WireLen(pat.witness_checks.len()));
        for item in &pat.witness_checks {
            self.enc_check(encoded, item);
        }
        pattern_wire.write_len(encoded, WireLen(pat.count_specs.len()));
        for spec in &pat.count_specs {
            self.enc_node_check(encoded, &spec.child_check);
            pattern_wire.write_len(encoded, WireLen(spec.child_ordinals.len()));
            for ord in &spec.child_ordinals {
                operators.enc_comparator(encoded, ord.op);
                pattern_wire.write_u32(encoded, WireU32(ord.ordinal.0));
            }
        }
        pattern_wire.write_len(encoded, WireLen(pat.anchor_plans.len()));
        for plan in &pat.anchor_plans {
            pattern_wire.write_u8(encoded, WireU8(plan.anchor_reg.0));
            pattern_wire.write_len(encoded, WireLen(plan.hop_ops.len()));
            for &hop in &plan.hop_ops {
                self.enc_hop_op(encoded, hop);
            }
            pattern_wire.write_u8(encoded, WireU8(plan.weight.0));
        }
        pattern_wire.write_len(encoded, WireLen(pat.emitted_regs.len()));
        for reg in &pat.emitted_regs {
            pattern_wire.write_u8(encoded, WireU8(reg.0));
        }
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
        let operators = &self.format.operators;
        let pattern_wire = &self.format.pattern_wire;
        let reg_header = pattern_wire.read_vec_header(unread)?;
        let mut reg_nodes = Vec::with_capacity(reg_header.prealloc.0);
        for _ in 0..reg_header.count.0 {
            reg_nodes.push(self.dec_node_check(unread)?);
        }
        let axis_header = pattern_wire.read_vec_header(unread)?;
        let mut axis_specs = Vec::with_capacity(axis_header.prealloc.0);
        for _ in 0..axis_header.count.0 {
            axis_specs.push(PatternAxisSpecSnapshot {
                axis_dir: self.dec_axis_dir(unread)?,
                domain_check: self.dec_node_check(unread)?,
                exists_mark: operators.dec_exists_mark(unread)?,
            });
        }
        let guard_header = pattern_wire.read_vec_header(unread)?;
        let mut pattern_guards = Vec::with_capacity(guard_header.prealloc.0);
        for _ in 0..guard_header.count.0 {
            pattern_guards.push(self.dec_pattern_guard(unread)?);
        }
        let witness_header = pattern_wire.read_vec_header(unread)?;
        let mut witness_checks = Vec::with_capacity(witness_header.prealloc.0);
        for _ in 0..witness_header.count.0 {
            witness_checks.push(self.dec_check(unread)?);
        }
        let count_header = pattern_wire.read_vec_header(unread)?;
        let mut count_specs = Vec::with_capacity(count_header.prealloc.0);
        for _ in 0..count_header.count.0 {
            let child_check = self.dec_node_check(unread)?;
            let ord_header = pattern_wire.read_vec_header(unread)?;
            let mut child_ordinals = Vec::with_capacity(ord_header.prealloc.0);
            for _ in 0..ord_header.count.0 {
                child_ordinals.push(ChildOrdinalGuardSnapshot {
                    op: operators.dec_comparator(unread)?,
                    ordinal: OrdinalValue(pattern_wire.read_u32(unread)?.0),
                });
            }
            count_specs.push(ChildCountSpecSnapshot {
                child_check,
                child_ordinals,
            });
        }
        let anchor_header = pattern_wire.read_vec_header(unread)?;
        let mut anchor_plans = Vec::with_capacity(anchor_header.prealloc.0);
        for _ in 0..anchor_header.count.0 {
            let anchor_reg = PatternRegIndex(pattern_wire.read_u8(unread)?.0);
            let hop_header = pattern_wire.read_vec_header(unread)?;
            let mut hop_ops = Vec::with_capacity(hop_header.prealloc.0);
            for _ in 0..hop_header.count.0 {
                hop_ops.push(self.dec_hop_op(unread)?);
            }
            let weight = BranchWeight(pattern_wire.read_u8(unread)?.0);
            anchor_plans.push(AnchorPlanSnapshot {
                anchor_reg,
                hop_ops,
                weight,
            });
        }
        let emit_header = pattern_wire.read_vec_header(unread)?;
        let mut emitted_regs = Vec::with_capacity(emit_header.prealloc.0);
        for _ in 0..emit_header.count.0 {
            emitted_regs.push(PatternRegIndex(pattern_wire.read_u8(unread)?.0));
        }
        let demands = PatternDemandSnapshot {
            upstream_text_kinds: self.dec_words(unread)?.0,
            upstream_text_fields: self.dec_words(unread)?.0,
            rhs_text_kinds: self.dec_words(unread)?.0,
            rhs_text_fields: self.dec_words(unread)?.0,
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
