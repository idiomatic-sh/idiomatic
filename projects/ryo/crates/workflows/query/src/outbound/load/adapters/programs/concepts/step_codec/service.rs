//! Direct binary wire encoding and decoding for [`PreparedStepSnapshot`] and [`ScalarSnapshot`].

use super::super::super::types::CodecPrimitives;
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireI128, WireOwnedBytes, WireStr, WireTag, WireU8, WireU16, WireU32,
    WireU64,
};
use ryo_operators::{
    BoundOperationSnapshot, BoundPredicateSnapshot, CandidatesSnapshot, FaultRiskSnapshot,
    FileDomainSnapshot, FloatBitPattern, GlobPoolId, LiteralText, MembershipSnapshot,
    MultiplicityBlindnessSnapshot, MultiplicitySnapshot, NodeProfileSnapshot, OptionalAdmission,
    OptionalFloatBits, OptionalSuccessor, PreparedStepSnapshot, ProbeReachabilitySnapshot,
    RankMappingSnapshot, RecipeScopeSnapshot, RegexPoolId, RegexReason, RelationDepsMask,
    RelationOverflowSnapshot, ScalarSnapshot, ScanSelectivitySnapshot, SelectionSnapshot,
    SnapshotBytes, SnapshotWord, SourceOrdinal, SubgraphWeightValue, SuccessorValue,
    SymbolSetPoolId, TraversalCostSnapshot, WordList,
};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::{schema::ColumnNumber, types::CellWord};

use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;

/// Bitmask for packed `NodeProfile` flags: `heavy_traversal`.
const PROFILE_FLAG_HEAVY_TRAVERSAL: u8 = 1_u8 << 0;
/// Bitmask for packed `NodeProfile` flags: `unfiltered_scan`.
const PROFILE_FLAG_UNFILTERED_SCAN: u8 = 1_u8 << 1;
/// Bitmask for packed `NodeProfile` flags: `subgraph_may_fault`.
const PROFILE_FLAG_SUBGRAPH_MAY_FAULT: u8 = 1_u8 << 2;
/// Bitmask for packed `NodeProfile` flags: `single_file_clean`.
const PROFILE_FLAG_SINGLE_FILE_CLEAN: u8 = 1_u8 << 3;
/// Bitmask for packed `NodeProfile` flags: `relation_deps_overflow`.
const PROFILE_FLAG_RELATION_DEPS_OVERFLOW: u8 = 1_u8 << 4;
/// Bitmask for packed `NodeProfile` flags: `probe_reachable`.
const PROFILE_FLAG_PROBE_REACHABLE: u8 = 1_u8 << 5;
/// Valid bitmask for packed `NodeProfile` flags.
const PROFILE_FLAGS_MASK: u8 = PROFILE_FLAG_HEAVY_TRAVERSAL
    | PROFILE_FLAG_UNFILTERED_SCAN
    | PROFILE_FLAG_SUBGRAPH_MAY_FAULT
    | PROFILE_FLAG_SINGLE_FILE_CLEAN
    | PROFILE_FLAG_RELATION_DEPS_OVERFLOW
    | PROFILE_FLAG_PROBE_REACHABLE;

/// Checked wire codecs for prepared step recipes and scalar expressions.
pub(in crate::outbound::load) trait StepCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Pack the physical node's execution flags.
    fn enc_profile(&self, encoded: &mut WireOwnedBytes, profile: &NodeProfileSnapshot);
    /// Restore and validate a node profile.
    fn dec_profile(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<NodeProfileSnapshot, PackDecodeFault>;
    /// Write [`PreparedStepSnapshot`].
    fn enc_prepared_step(&self, encoded: &mut WireOwnedBytes, step: &PreparedStepSnapshot);
    /// Read [`PreparedStepSnapshot`].
    fn dec_prepared_step(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PreparedStepSnapshot, PackDecodeFault>;
}

/// [`StepCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct StepCodecService<W, O, I> {
    /// Shared wire and operator format.
    primitives: CodecPrimitives<W, O>,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    I: instrumentation::Instruments,
> StepCodecService<W, O, I>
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

    /// Write [`MembershipSnapshot`].
    fn enc_membership(&self, encoded: &mut WireOwnedBytes, mode: MembershipSnapshot) {
        let tag = match mode {
            MembershipSnapshot::Inside => 0_u8,
            MembershipSnapshot::Outside => 1_u8,
            MembershipSnapshot::OutsidePresent => 2_u8,
        };
        self.primitives.wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`MembershipSnapshot`].
    fn dec_membership(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<MembershipSnapshot, PackDecodeFault> {
        match self.primitives.wire.read_tag(unread)?.0 {
            0_u8 => Ok(MembershipSnapshot::Inside),
            1_u8 => Ok(MembershipSnapshot::Outside),
            2_u8 => Ok(MembershipSnapshot::OutsidePresent),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`OptionalFloatBits`].
    fn enc_opt_float(&self, encoded: &mut WireOwnedBytes, value: OptionalFloatBits) {
        match value {
            OptionalFloatBits::Absent => self.primitives.wire.write_tag(encoded, WireTag(0_u8)),
            OptionalFloatBits::Bits(bits) => {
                self.primitives.wire.write_tag(encoded, WireTag(1_u8));
                self.primitives
                    .wire
                    .write_u64_fixed(encoded, WireU64(bits.0));
            }
        }
    }

    /// Read [`OptionalFloatBits`].
    fn dec_opt_float(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OptionalFloatBits, PackDecodeFault> {
        match self.primitives.wire.read_tag(unread)?.0 {
            0_u8 => Ok(OptionalFloatBits::Absent),
            1_u8 => Ok(OptionalFloatBits::Bits(FloatBitPattern(
                self.primitives.wire.read_u64_fixed(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`BoundPredicateSnapshot`].
    fn enc_predicate(&self, encoded: &mut WireOwnedBytes, pred: &BoundPredicateSnapshot) {
        let wire = &self.primitives.wire;
        match pred {
            BoundPredicateSnapshot::Prefix(bytes) => {
                wire.write_tag(encoded, WireTag(0_u8));
                wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BoundPredicateSnapshot::Suffix(bytes) => {
                wire.write_tag(encoded, WireTag(1_u8));
                wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BoundPredicateSnapshot::Regex(id) => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
            BoundPredicateSnapshot::Globs(id) => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
            BoundPredicateSnapshot::Natural(text) => {
                wire.write_tag(encoded, WireTag(4_u8));
                wire.write_str(encoded, WireStr(text.as_ref()));
            }
            BoundPredicateSnapshot::Numeric(val) => {
                wire.write_tag(encoded, WireTag(5_u8));
                self.enc_opt_float(encoded, *val);
            }
            BoundPredicateSnapshot::Finite(val) => {
                wire.write_tag(encoded, WireTag(6_u8));
                self.enc_opt_float(encoded, *val);
            }
            BoundPredicateSnapshot::Successor(val) => {
                wire.write_tag(encoded, WireTag(7_u8));
                match val {
                    OptionalSuccessor::Absent => {
                        wire.write_tag(encoded, WireTag(0_u8));
                    }
                    OptionalSuccessor::Value(num) => {
                        wire.write_tag(encoded, WireTag(1_u8));
                        wire.write_i128(encoded, WireI128(num.0));
                    }
                }
            }
        }
    }

    /// Read [`BoundPredicateSnapshot`].
    fn dec_predicate(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<BoundPredicateSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(BoundPredicateSnapshot::Prefix(SnapshotBytes(
                wire.read_bytes(unread)?.0,
            ))),
            1_u8 => Ok(BoundPredicateSnapshot::Suffix(SnapshotBytes(
                wire.read_bytes(unread)?.0,
            ))),
            2_u8 => Ok(BoundPredicateSnapshot::Regex(RegexPoolId(
                wire.read_u32(unread)?.0,
            ))),
            3_u8 => Ok(BoundPredicateSnapshot::Globs(GlobPoolId(
                wire.read_u32(unread)?.0,
            ))),
            4_u8 => Ok(BoundPredicateSnapshot::Natural(LiteralText::from(
                wire.read_string(unread)?.0,
            ))),
            5_u8 => Ok(BoundPredicateSnapshot::Numeric(self.dec_opt_float(unread)?)),
            6_u8 => Ok(BoundPredicateSnapshot::Finite(self.dec_opt_float(unread)?)),
            7_u8 => {
                let val = match wire.read_tag(unread)?.0 {
                    0_u8 => OptionalSuccessor::Absent,
                    1_u8 => OptionalSuccessor::Value(SuccessorValue(wire.read_i128(unread)?.0)),
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                Ok(BoundPredicateSnapshot::Successor(val))
            }
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`ScalarSnapshot`].
    fn enc_scalar(&self, encoded: &mut WireOwnedBytes, scalar: &ScalarSnapshot) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        match scalar {
            ScalarSnapshot::Column(src, col, kind) => {
                wire.write_tag(encoded, WireTag(0_u8));
                wire.write_u64(
                    encoded,
                    WireU64(u64::try_from(usize::from(*src)).unwrap_or(u64::MAX)),
                );
                wire.write_u32(encoded, WireU32(u32::from(*col)));
                operators.enc_cell_kind(encoded, *kind);
            }
            ScalarSnapshot::Value(kind, word) => {
                wire.write_tag(encoded, WireTag(1_u8));
                operators.enc_cell_kind(encoded, *kind);
                wire.write_u64(encoded, WireU64(u64::from(*word)));
            }
            ScalarSnapshot::Compare(op, lhs, rhs) => {
                wire.write_tag(encoded, WireTag(2_u8));
                operators.enc_comparator(encoded, *op);
                self.enc_scalar(encoded, lhs);
                self.enc_scalar(encoded, rhs);
            }
            ScalarSnapshot::And(lhs, rhs) => {
                wire.write_tag(encoded, WireTag(3_u8));
                self.enc_scalar(encoded, lhs);
                self.enc_scalar(encoded, rhs);
            }
            ScalarSnapshot::Or(lhs, rhs) => {
                wire.write_tag(encoded, WireTag(4_u8));
                self.enc_scalar(encoded, lhs);
                self.enc_scalar(encoded, rhs);
            }
            ScalarSnapshot::Not(inner) => {
                wire.write_tag(encoded, WireTag(5_u8));
                self.enc_scalar(encoded, inner);
            }
            ScalarSnapshot::Member(subj, items, mode) => {
                wire.write_tag(encoded, WireTag(6_u8));
                self.enc_scalar(encoded, subj);
                wire.write_slice(encoded, items, |buf, item| self.enc_scalar(buf, item));
                self.enc_membership(encoded, *mode);
            }
            ScalarSnapshot::MemberSet(subj, kind, id, mode) => {
                wire.write_tag(encoded, WireTag(7_u8));
                self.enc_scalar(encoded, subj);
                operators.enc_cell_kind(encoded, *kind);
                wire.write_u32(encoded, WireU32(id.0));
                self.enc_membership(encoded, *mode);
            }
            ScalarSnapshot::Test(pred, subj) => {
                wire.write_tag(encoded, WireTag(8_u8));
                self.enc_predicate(encoded, pred);
                self.enc_scalar(encoded, subj);
            }
            ScalarSnapshot::RejectedPattern(pat, reason, args) => {
                wire.write_tag(encoded, WireTag(9_u8));
                wire.write_str(encoded, WireStr(pat.as_ref()));
                wire.write_str(encoded, WireStr(reason.as_ref()));
                wire.write_slice(encoded, args, |buf, item| self.enc_scalar(buf, item));
            }
            ScalarSnapshot::Call(func, args) => {
                wire.write_tag(encoded, WireTag(10_u8));
                operators.enc_function(encoded, *func);
                wire.write_slice(encoded, args, |buf, item| self.enc_scalar(buf, item));
            }
        }
    }

    /// Read [`ScalarSnapshot`] with bounded nesting depth.
    fn dec_scalar(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<ScalarSnapshot, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        let next = wire.descend_depth(depth)?;
        match wire.read_tag(unread)?.0 {
            0_u8 => {
                let raw = wire.read_u64(unread)?.0;
                let src = usize::try_from(raw).map_err(|_err| PackDecodeFault::InvalidDomain)?;
                let col = ColumnNumber::from(wire.read_u32(unread)?.0);
                let kind = operators.dec_cell_kind(unread)?;
                Ok(ScalarSnapshot::Column(SourceOrdinal::from(src), col, kind))
            }
            1_u8 => Ok(ScalarSnapshot::Value(
                operators.dec_cell_kind(unread)?,
                CellWord::from(wire.read_u64(unread)?.0),
            )),
            2_u8 => Ok(ScalarSnapshot::Compare(
                operators.dec_comparator(unread)?,
                Box::new(self.dec_scalar(unread, next)?),
                Box::new(self.dec_scalar(unread, next)?),
            )),
            3_u8 => Ok(ScalarSnapshot::And(
                Box::new(self.dec_scalar(unread, next)?),
                Box::new(self.dec_scalar(unread, next)?),
            )),
            4_u8 => Ok(ScalarSnapshot::Or(
                Box::new(self.dec_scalar(unread, next)?),
                Box::new(self.dec_scalar(unread, next)?),
            )),
            5_u8 => Ok(ScalarSnapshot::Not(Box::new(
                self.dec_scalar(unread, next)?,
            ))),
            6_u8 => Ok(ScalarSnapshot::Member(
                Box::new(self.dec_scalar(unread, next)?),
                wire.read_vec(unread, |cur| self.dec_scalar(cur, next))?,
                self.dec_membership(unread)?,
            )),
            7_u8 => Ok(ScalarSnapshot::MemberSet(
                Box::new(self.dec_scalar(unread, next)?),
                operators.dec_cell_kind(unread)?,
                SymbolSetPoolId(wire.read_u32(unread)?.0),
                self.dec_membership(unread)?,
            )),
            8_u8 => Ok(ScalarSnapshot::Test(
                self.dec_predicate(unread)?,
                Box::new(self.dec_scalar(unread, next)?),
            )),
            9_u8 => Ok(ScalarSnapshot::RejectedPattern(
                LiteralText::from(wire.read_string(unread)?.0),
                RegexReason::from(wire.read_string(unread)?.0),
                wire.read_vec(unread, |cur| self.dec_scalar(cur, next))?,
            )),
            10_u8 => Ok(ScalarSnapshot::Call(
                operators.dec_function(unread)?,
                wire.read_vec(unread, |cur| self.dec_scalar(cur, next))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`SelectionSnapshot`].
    fn enc_selection(&self, encoded: &mut WireOwnedBytes, sel: &SelectionSnapshot) {
        let wire = &self.primitives.wire;
        match &sel.select_admission {
            OptionalAdmission::Absent => wire.write_tag(encoded, WireTag(0_u8)),
            OptionalAdmission::Fault(fault) => {
                wire.write_tag(encoded, WireTag(1_u8));
                self.primitives.operators.enc_fault(encoded, fault);
            }
        }
        match &sel.select_candidates {
            CandidatesSnapshot::All => wire.write_tag(encoded, WireTag(0_u8)),
            CandidatesSnapshot::Literal { column, key } => {
                wire.write_tag(encoded, WireTag(1_u8));
                wire.write_u32(encoded, WireU32(u32::from(*column)));
                wire.write_u64(encoded, WireU64(u64::from(*key)));
            }
            CandidatesSnapshot::Member { column, keys } => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_u32(encoded, WireU32(u32::from(*column)));
                wire.write_slice(encoded, &keys.0, |buf, word| {
                    wire.write_u64(buf, WireU64(word.0));
                });
            }
            CandidatesSnapshot::Pair { left, right } => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_u32(encoded, WireU32(u32::from(*left)));
                wire.write_u32(encoded, WireU32(u32::from(*right)));
            }
        }
        wire.write_slice(encoded, &sel.select_values, |buf, item| {
            self.enc_scalar(buf, item);
        });
        self.enc_scalar(encoded, &sel.select_condition);
        let mult_tag = match sel.select_multiplicity {
            MultiplicitySnapshot::All => 0_u8,
            MultiplicitySnapshot::Distinct => 1_u8,
        };
        wire.write_tag(encoded, WireTag(mult_tag));
    }

    /// Read [`SelectionSnapshot`].
    fn dec_selection(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SelectionSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        let select_admission = match wire.read_tag(unread)?.0 {
            0_u8 => OptionalAdmission::Absent,
            1_u8 => {
                OptionalAdmission::Fault(Box::new(self.primitives.operators.dec_fault(unread)?))
            }
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let select_candidates = match wire.read_tag(unread)?.0 {
            0_u8 => CandidatesSnapshot::All,
            1_u8 => CandidatesSnapshot::Literal {
                column: ColumnNumber::from(wire.read_u32(unread)?.0),
                key: CellWord::from(wire.read_u64(unread)?.0),
            },
            2_u8 => CandidatesSnapshot::Member {
                column: ColumnNumber::from(wire.read_u32(unread)?.0),
                keys: WordList(
                    wire.read_vec(unread, |cur| Ok(SnapshotWord(wire.read_u64(cur)?.0)))?,
                ),
            },
            3_u8 => CandidatesSnapshot::Pair {
                left: ColumnNumber::from(wire.read_u32(unread)?.0),
                right: ColumnNumber::from(wire.read_u32(unread)?.0),
            },
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let select_values = wire.read_vec(unread, |cur| self.dec_scalar(cur, WireDepth(0_u8)))?;
        let select_condition = self.dec_scalar(unread, WireDepth(0_u8))?;
        let select_multiplicity = match wire.read_tag(unread)?.0 {
            0_u8 => MultiplicitySnapshot::All,
            1_u8 => MultiplicitySnapshot::Distinct,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(SelectionSnapshot {
            select_admission,
            select_candidates,
            select_values,
            select_condition,
            select_multiplicity,
        })
    }
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    I: instrumentation::Instruments,
> StepCodec for StepCodecService<W, O, I>
{
    type Instruments = I;
    /// Write [`NodeProfileSnapshot`].
    fn enc_profile(&self, encoded: &mut WireOwnedBytes, profile: &NodeProfileSnapshot) {
        let wire = &self.primitives.wire;
        let mut flags = 0_u8;
        if matches!(profile.heavy_traversal, TraversalCostSnapshot::Heavy) {
            flags |= PROFILE_FLAG_HEAVY_TRAVERSAL;
        }
        if matches!(profile.unfiltered_scan, ScanSelectivitySnapshot::Unfiltered) {
            flags |= PROFILE_FLAG_UNFILTERED_SCAN;
        }
        if matches!(profile.subgraph_may_fault, FaultRiskSnapshot::MayFault) {
            flags |= PROFILE_FLAG_SUBGRAPH_MAY_FAULT;
        }
        if matches!(profile.file_domain, FileDomainSnapshot::SingleFileClean) {
            flags |= PROFILE_FLAG_SINGLE_FILE_CLEAN;
        }
        if matches!(
            profile.relation_deps_overflow,
            RelationOverflowSnapshot::Overflow
        ) {
            flags |= PROFILE_FLAG_RELATION_DEPS_OVERFLOW;
        }
        if matches!(
            profile.probe_reachable,
            ProbeReachabilitySnapshot::HeavyPartition
        ) {
            flags |= PROFILE_FLAG_PROBE_REACHABLE;
        }
        wire.write_u8(encoded, WireU8(flags));
        wire.write_u16(encoded, WireU16(profile.subgraph_weight.0));
        let mult = match profile.multiplicity_blind {
            MultiplicityBlindnessSnapshot::Observing => 0_u8,
            MultiplicityBlindnessSnapshot::BlindDirectDedup => 1_u8,
            MultiplicityBlindnessSnapshot::Blind => 2_u8,
        };
        wire.write_tag(encoded, WireTag(mult));
        wire.write_u64(encoded, WireU64(profile.relation_deps_mask.0));
    }

    /// Read [`NodeProfileSnapshot`].
    fn dec_profile(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<NodeProfileSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        let flags = wire.read_u8(unread)?.0;
        if (flags & !PROFILE_FLAGS_MASK) != 0_u8 {
            return Err(PackDecodeFault::InvalidDomain);
        }
        let subgraph_weight = SubgraphWeightValue(wire.read_u16(unread)?.0);
        let multiplicity_blind = match wire.read_tag(unread)?.0 {
            0_u8 => MultiplicityBlindnessSnapshot::Observing,
            1_u8 => MultiplicityBlindnessSnapshot::BlindDirectDedup,
            2_u8 => MultiplicityBlindnessSnapshot::Blind,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let relation_deps_mask = RelationDepsMask(wire.read_u64(unread)?.0);
        Ok(NodeProfileSnapshot {
            heavy_traversal: if (flags & PROFILE_FLAG_HEAVY_TRAVERSAL) != 0_u8 {
                TraversalCostSnapshot::Heavy
            } else {
                TraversalCostSnapshot::Light
            },
            subgraph_weight,
            unfiltered_scan: if (flags & PROFILE_FLAG_UNFILTERED_SCAN) != 0_u8 {
                ScanSelectivitySnapshot::Unfiltered
            } else {
                ScanSelectivitySnapshot::Selective
            },
            subgraph_may_fault: if (flags & PROFILE_FLAG_SUBGRAPH_MAY_FAULT) != 0_u8 {
                FaultRiskSnapshot::MayFault
            } else {
                FaultRiskSnapshot::Clean
            },
            file_domain: if (flags & PROFILE_FLAG_SINGLE_FILE_CLEAN) != 0_u8 {
                FileDomainSnapshot::SingleFileClean
            } else {
                FileDomainSnapshot::General
            },
            multiplicity_blind,
            relation_deps_mask,
            relation_deps_overflow: if (flags & PROFILE_FLAG_RELATION_DEPS_OVERFLOW) != 0_u8 {
                RelationOverflowSnapshot::Overflow
            } else {
                RelationOverflowSnapshot::Bounded
            },
            probe_reachable: if (flags & PROFILE_FLAG_PROBE_REACHABLE) != 0_u8 {
                ProbeReachabilitySnapshot::HeavyPartition
            } else {
                ProbeReachabilitySnapshot::None
            },
        })
    }

    fn enc_prepared_step(&self, encoded: &mut WireOwnedBytes, step: &PreparedStepSnapshot) {
        let wire = &self.primitives.wire;
        self.primitives
            .operators
            .enc_operator_name(encoded, step.operator);
        match &step.payload {
            BoundOperationSnapshot::Read => wire.write_tag(encoded, WireTag(0_u8)),
            BoundOperationSnapshot::Pattern(res) => {
                wire.write_tag(encoded, WireTag(1_u8));
                match res {
                    Ok(id) => {
                        wire.write_tag(encoded, WireTag(0_u8));
                        wire.write_u32(encoded, WireU32(id.0));
                    }
                    Err(fault) => {
                        wire.write_tag(encoded, WireTag(1_u8));
                        self.primitives.operators.enc_fault(encoded, fault);
                    }
                }
            }
            BoundOperationSnapshot::Select(sel) => {
                wire.write_tag(encoded, WireTag(2_u8));
                self.instruments.measure(
                    concat!(module_path!(), stringify!(::enc_selection)).into(),
                    || {
                        self.enc_selection(encoded, sel);
                    },
                );
            }
            BoundOperationSnapshot::Ranks(res) => {
                wire.write_tag(encoded, WireTag(3_u8));
                match res {
                    Ok(pairs) => {
                        wire.write_tag(encoded, WireTag(0_u8));
                        wire.write_slice(encoded, pairs, |buf, pair| {
                            wire.write_bytes(buf, WireBytes(&pair.spelling.0));
                            wire.write_u64(buf, WireU64(u64::from(pair.word)));
                        });
                    }
                    Err(fault) => {
                        wire.write_tag(encoded, WireTag(1_u8));
                        self.primitives.operators.enc_fault(encoded, fault);
                    }
                }
            }
            BoundOperationSnapshot::Columns(cols) => {
                wire.write_tag(encoded, WireTag(4_u8));
                wire.write_slice(encoded, cols, |buf, &col| {
                    wire.write_u32(buf, WireU32(u32::from(col)));
                });
            }
            BoundOperationSnapshot::Rows(rows) => {
                wire.write_tag(encoded, WireTag(5_u8));
                wire.write_slice(encoded, rows, |buf, row| {
                    wire.write_slice(buf, row, |inner, &id| {
                        wire.write_u32(inner, WireU32(u32::from(id)));
                    });
                });
            }
        }
        let scope_tag = match step.recipe_scope {
            RecipeScopeSnapshot::Graph => 0_u8,
            RecipeScopeSnapshot::Worker => 1_u8,
        };
        wire.write_tag(encoded, WireTag(scope_tag));
    }

    fn dec_prepared_step(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PreparedStepSnapshot, PackDecodeFault> {
        let wire = &self.primitives.wire;
        let operator = self.primitives.operators.dec_operator_name(unread)?;
        let payload = match wire.read_tag(unread)?.0 {
            0_u8 => BoundOperationSnapshot::Read,
            1_u8 => BoundOperationSnapshot::Pattern(match wire.read_tag(unread)?.0 {
                0_u8 => Ok(RegexPoolId(wire.read_u32(unread)?.0)),
                1_u8 => Err(self.primitives.operators.dec_fault(unread)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            }),
            2_u8 => BoundOperationSnapshot::Select(self.dec_selection(unread)?),
            3_u8 => BoundOperationSnapshot::Ranks(match wire.read_tag(unread)?.0 {
                0_u8 => Ok(wire.read_vec(unread, |cur| {
                    Ok(RankMappingSnapshot {
                        spelling: SnapshotBytes(wire.read_bytes(cur)?.0),
                        word: CellWord::from(wire.read_u64(cur)?.0),
                    })
                })?),
                1_u8 => Err(self.primitives.operators.dec_fault(unread)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            }),
            4_u8 => BoundOperationSnapshot::Columns(
                wire.read_vec(unread, |cur| Ok(ColumnNumber::from(wire.read_u32(cur)?.0)))?,
            ),
            5_u8 => BoundOperationSnapshot::Rows(wire.read_vec(unread, |cur| {
                wire.read_vec(cur, |inner| Ok(TextId::from(wire.read_u32(inner)?.0)))
            })?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let recipe_scope = match wire.read_tag(unread)?.0 {
            0_u8 => RecipeScopeSnapshot::Graph,
            1_u8 => RecipeScopeSnapshot::Worker,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(PreparedStepSnapshot {
            operator,
            payload,
            recipe_scope,
        })
    }
}
