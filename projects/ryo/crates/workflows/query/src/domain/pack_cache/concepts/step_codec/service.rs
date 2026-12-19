//! Direct binary wire encoding and decoding for [`PreparedStepSnapshot`] and [`ScalarSnapshot`].

use super::super::super::types::PackDecodeFault;
use super::super::operator_codec::interface::OperatorCodecServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireI128, WireLen, WireOwnedBytes, WireStr, WireTag, WireU8, WireU16,
    WireU32, WireU64,
};
use super::interface::StepCodecServicePort;
use instrumentation::Instruments;
use ryo_operators::compare::types::{LiteralText, RegexReason};
use ryo_operators::snapshot::schema::{GlobPoolId, RegexPoolId, SnapshotBytes, SnapshotWord};
use ryo_operators::snapshot::types::{
    BoundOperationSnapshot, BoundPredicateSnapshot, CandidatesSnapshot, FaultRiskSnapshot,
    FileDomainSnapshot, FloatBitPattern, MembershipSnapshot, MultiplicityBlindnessSnapshot,
    MultiplicitySnapshot, NodeProfileSnapshot, OptionalAdmission, OptionalFloatBits,
    OptionalSuccessor, PreparedStepSnapshot, ProbeReachabilitySnapshot, RankMappingSnapshot,
    RecipeScopeSnapshot, RelationDepsMask, RelationOverflowSnapshot, ScalarSnapshot,
    ScanSelectivitySnapshot, SelectionSnapshot, SubgraphWeightValue, SuccessorValue,
    SymbolSetPoolId, TraversalCostSnapshot, WordList,
};
use ryo_operators::steps::types::SourceOrdinal;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;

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

/// [`StepCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct StepCodecService<W, O, I> {
    /// Binary representation and checked cursor operations.
    step_wire: W,
    /// Primitive operator values in the same binary format.
    operators: O,
    /// Recorder supplied by the composition root.
    instruments: I,
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    I: Instruments,
> StepCodecService<W, O, I>
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(wire: W, operators: O, instruments: I) -> Self {
        Self {
            step_wire: wire,
            operators,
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
        self.step_wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`MembershipSnapshot`].
    fn dec_membership(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<MembershipSnapshot, PackDecodeFault> {
        match self.step_wire.read_tag(unread)?.0 {
            0_u8 => Ok(MembershipSnapshot::Inside),
            1_u8 => Ok(MembershipSnapshot::Outside),
            2_u8 => Ok(MembershipSnapshot::OutsidePresent),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`OptionalFloatBits`].
    fn enc_opt_float(&self, encoded: &mut WireOwnedBytes, value: OptionalFloatBits) {
        match value {
            OptionalFloatBits::Absent => self.step_wire.write_tag(encoded, WireTag(0_u8)),
            OptionalFloatBits::Bits(bits) => {
                self.step_wire.write_tag(encoded, WireTag(1_u8));
                self.step_wire.write_u64_fixed(encoded, WireU64(bits.0));
            }
        }
    }

    /// Read [`OptionalFloatBits`].
    fn dec_opt_float(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OptionalFloatBits, PackDecodeFault> {
        match self.step_wire.read_tag(unread)?.0 {
            0_u8 => Ok(OptionalFloatBits::Absent),
            1_u8 => Ok(OptionalFloatBits::Bits(FloatBitPattern(
                self.step_wire.read_u64_fixed(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`BoundPredicateSnapshot`].
    fn enc_predicate(&self, encoded: &mut WireOwnedBytes, pred: &BoundPredicateSnapshot) {
        match pred {
            BoundPredicateSnapshot::Prefix(bytes) => {
                self.step_wire.write_tag(encoded, WireTag(0_u8));
                self.step_wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BoundPredicateSnapshot::Suffix(bytes) => {
                self.step_wire.write_tag(encoded, WireTag(1_u8));
                self.step_wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BoundPredicateSnapshot::Regex(id) => {
                self.step_wire.write_tag(encoded, WireTag(2_u8));
                self.step_wire.write_u32(encoded, WireU32(id.0));
            }
            BoundPredicateSnapshot::Globs(id) => {
                self.step_wire.write_tag(encoded, WireTag(3_u8));
                self.step_wire.write_u32(encoded, WireU32(id.0));
            }
            BoundPredicateSnapshot::Natural(text) => {
                self.step_wire.write_tag(encoded, WireTag(4_u8));
                self.step_wire.write_str(encoded, WireStr(text.as_ref()));
            }
            BoundPredicateSnapshot::Numeric(val) => {
                self.step_wire.write_tag(encoded, WireTag(5_u8));
                self.enc_opt_float(encoded, *val);
            }
            BoundPredicateSnapshot::Finite(val) => {
                self.step_wire.write_tag(encoded, WireTag(6_u8));
                self.enc_opt_float(encoded, *val);
            }
            BoundPredicateSnapshot::Successor(val) => {
                self.step_wire.write_tag(encoded, WireTag(7_u8));
                match val {
                    OptionalSuccessor::Absent => {
                        self.step_wire.write_tag(encoded, WireTag(0_u8));
                    }
                    OptionalSuccessor::Value(num) => {
                        self.step_wire.write_tag(encoded, WireTag(1_u8));
                        self.step_wire.write_i128(encoded, WireI128(num.0));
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
        match self.step_wire.read_tag(unread)?.0 {
            0_u8 => Ok(BoundPredicateSnapshot::Prefix(SnapshotBytes(
                self.step_wire.read_bytes(unread)?.0,
            ))),
            1_u8 => Ok(BoundPredicateSnapshot::Suffix(SnapshotBytes(
                self.step_wire.read_bytes(unread)?.0,
            ))),
            2_u8 => Ok(BoundPredicateSnapshot::Regex(RegexPoolId(
                self.step_wire.read_u32(unread)?.0,
            ))),
            3_u8 => Ok(BoundPredicateSnapshot::Globs(GlobPoolId(
                self.step_wire.read_u32(unread)?.0,
            ))),
            4_u8 => Ok(BoundPredicateSnapshot::Natural(LiteralText::from(
                self.step_wire.read_string(unread)?.0,
            ))),
            5_u8 => Ok(BoundPredicateSnapshot::Numeric(self.dec_opt_float(unread)?)),
            6_u8 => Ok(BoundPredicateSnapshot::Finite(self.dec_opt_float(unread)?)),
            7_u8 => {
                let val = match self.step_wire.read_tag(unread)?.0 {
                    0_u8 => OptionalSuccessor::Absent,
                    1_u8 => OptionalSuccessor::Value(SuccessorValue(
                        self.step_wire.read_i128(unread)?.0,
                    )),
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                Ok(BoundPredicateSnapshot::Successor(val))
            }
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`ScalarSnapshot`].
    fn enc_scalar(&self, encoded: &mut WireOwnedBytes, scalar: &ScalarSnapshot) {
        match scalar {
            ScalarSnapshot::Column(src, col, kind) => {
                self.step_wire.write_tag(encoded, WireTag(0_u8));
                self.step_wire.write_u64(
                    encoded,
                    WireU64(u64::try_from(usize::from(*src)).unwrap_or(u64::MAX)),
                );
                self.step_wire.write_u32(encoded, WireU32(u32::from(*col)));
                self.operators.enc_cell_kind(encoded, *kind);
            }
            ScalarSnapshot::Value(kind, word) => {
                self.step_wire.write_tag(encoded, WireTag(1_u8));
                self.operators.enc_cell_kind(encoded, *kind);
                self.step_wire.write_u64(encoded, WireU64(u64::from(*word)));
            }
            ScalarSnapshot::Compare(op, lhs, rhs) => {
                self.step_wire.write_tag(encoded, WireTag(2_u8));
                self.operators.enc_comparator(encoded, *op);
                self.enc_scalar(encoded, lhs);
                self.enc_scalar(encoded, rhs);
            }
            ScalarSnapshot::And(lhs, rhs) => {
                self.step_wire.write_tag(encoded, WireTag(3_u8));
                self.enc_scalar(encoded, lhs);
                self.enc_scalar(encoded, rhs);
            }
            ScalarSnapshot::Or(lhs, rhs) => {
                self.step_wire.write_tag(encoded, WireTag(4_u8));
                self.enc_scalar(encoded, lhs);
                self.enc_scalar(encoded, rhs);
            }
            ScalarSnapshot::Not(inner) => {
                self.step_wire.write_tag(encoded, WireTag(5_u8));
                self.enc_scalar(encoded, inner);
            }
            ScalarSnapshot::Member(subj, items, mode) => {
                self.step_wire.write_tag(encoded, WireTag(6_u8));
                self.enc_scalar(encoded, subj);
                self.step_wire.write_len(encoded, WireLen(items.len()));
                for item in items {
                    self.enc_scalar(encoded, item);
                }
                self.enc_membership(encoded, *mode);
            }
            ScalarSnapshot::MemberSet(subj, kind, id, mode) => {
                self.step_wire.write_tag(encoded, WireTag(7_u8));
                self.enc_scalar(encoded, subj);
                self.operators.enc_cell_kind(encoded, *kind);
                self.step_wire.write_u32(encoded, WireU32(id.0));
                self.enc_membership(encoded, *mode);
            }
            ScalarSnapshot::Test(pred, subj) => {
                self.step_wire.write_tag(encoded, WireTag(8_u8));
                self.enc_predicate(encoded, pred);
                self.enc_scalar(encoded, subj);
            }
            ScalarSnapshot::RejectedPattern(pat, reason, args) => {
                self.step_wire.write_tag(encoded, WireTag(9_u8));
                self.step_wire.write_str(encoded, WireStr(pat.as_ref()));
                self.step_wire.write_str(encoded, WireStr(reason.as_ref()));
                self.step_wire.write_len(encoded, WireLen(args.len()));
                for item in args {
                    self.enc_scalar(encoded, item);
                }
            }
            ScalarSnapshot::Call(func, args) => {
                self.step_wire.write_tag(encoded, WireTag(10_u8));
                self.operators.enc_function(encoded, *func);
                self.step_wire.write_len(encoded, WireLen(args.len()));
                for item in args {
                    self.enc_scalar(encoded, item);
                }
            }
        }
    }

    /// Read [`ScalarSnapshot`] with bounded nesting depth.
    fn dec_scalar(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<ScalarSnapshot, PackDecodeFault> {
        let next = self.step_wire.descend_depth(depth)?;
        match self.step_wire.read_tag(unread)?.0 {
            0_u8 => {
                let raw = self.step_wire.read_u64(unread)?.0;
                let src = usize::try_from(raw).map_err(|_err| PackDecodeFault::InvalidDomain)?;
                let col = ColumnNumber::from(self.step_wire.read_u32(unread)?.0);
                let kind = self.operators.dec_cell_kind(unread)?;
                Ok(ScalarSnapshot::Column(SourceOrdinal::from(src), col, kind))
            }
            1_u8 => Ok(ScalarSnapshot::Value(
                self.operators.dec_cell_kind(unread)?,
                CellWord::from(self.step_wire.read_u64(unread)?.0),
            )),
            2_u8 => Ok(ScalarSnapshot::Compare(
                self.operators.dec_comparator(unread)?,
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
            6_u8 => {
                let subj = Box::new(self.dec_scalar(unread, next)?);
                let header = self.step_wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    items.push(self.dec_scalar(unread, next)?);
                }
                let mode = self.dec_membership(unread)?;
                Ok(ScalarSnapshot::Member(subj, items, mode))
            }
            7_u8 => Ok(ScalarSnapshot::MemberSet(
                Box::new(self.dec_scalar(unread, next)?),
                self.operators.dec_cell_kind(unread)?,
                SymbolSetPoolId(self.step_wire.read_u32(unread)?.0),
                self.dec_membership(unread)?,
            )),
            8_u8 => Ok(ScalarSnapshot::Test(
                self.dec_predicate(unread)?,
                Box::new(self.dec_scalar(unread, next)?),
            )),
            9_u8 => {
                let pat = LiteralText::from(self.step_wire.read_string(unread)?.0);
                let reason = RegexReason::from(self.step_wire.read_string(unread)?.0);
                let header = self.step_wire.read_vec_header(unread)?;
                let mut args = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    args.push(self.dec_scalar(unread, next)?);
                }
                Ok(ScalarSnapshot::RejectedPattern(pat, reason, args))
            }
            10_u8 => {
                let func = self.operators.dec_function(unread)?;
                let header = self.step_wire.read_vec_header(unread)?;
                let mut args = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    args.push(self.dec_scalar(unread, next)?);
                }
                Ok(ScalarSnapshot::Call(func, args))
            }
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`SelectionSnapshot`].
    fn enc_selection(&self, encoded: &mut WireOwnedBytes, sel: &SelectionSnapshot) {
        match &sel.select_admission {
            OptionalAdmission::Absent => self.step_wire.write_tag(encoded, WireTag(0_u8)),
            OptionalAdmission::Fault(fault) => {
                self.step_wire.write_tag(encoded, WireTag(1_u8));
                self.operators.enc_fault(encoded, fault);
            }
        }
        match &sel.select_candidates {
            CandidatesSnapshot::All => self.step_wire.write_tag(encoded, WireTag(0_u8)),
            CandidatesSnapshot::Literal { column, key } => {
                self.step_wire.write_tag(encoded, WireTag(1_u8));
                self.step_wire
                    .write_u32(encoded, WireU32(u32::from(*column)));
                self.step_wire.write_u64(encoded, WireU64(u64::from(*key)));
            }
            CandidatesSnapshot::Member { column, keys } => {
                self.step_wire.write_tag(encoded, WireTag(2_u8));
                self.step_wire
                    .write_u32(encoded, WireU32(u32::from(*column)));
                self.step_wire.write_len(encoded, WireLen(keys.0.len()));
                for word in &keys.0 {
                    self.step_wire.write_u64(encoded, WireU64(word.0));
                }
            }
            CandidatesSnapshot::Pair { left, right } => {
                self.step_wire.write_tag(encoded, WireTag(3_u8));
                self.step_wire.write_u32(encoded, WireU32(u32::from(*left)));
                self.step_wire
                    .write_u32(encoded, WireU32(u32::from(*right)));
            }
        }
        self.step_wire
            .write_len(encoded, WireLen(sel.select_values.len()));
        for item in &sel.select_values {
            self.enc_scalar(encoded, item);
        }
        self.enc_scalar(encoded, &sel.select_condition);
        let mult_tag = match sel.select_multiplicity {
            MultiplicitySnapshot::All => 0_u8,
            MultiplicitySnapshot::Distinct => 1_u8,
        };
        self.step_wire.write_tag(encoded, WireTag(mult_tag));
    }

    /// Read [`SelectionSnapshot`].
    fn dec_selection(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SelectionSnapshot, PackDecodeFault> {
        let select_admission = match self.step_wire.read_tag(unread)?.0 {
            0_u8 => OptionalAdmission::Absent,
            1_u8 => OptionalAdmission::Fault(Box::new(self.operators.dec_fault(unread)?)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let select_candidates = match self.step_wire.read_tag(unread)?.0 {
            0_u8 => CandidatesSnapshot::All,
            1_u8 => CandidatesSnapshot::Literal {
                column: ColumnNumber::from(self.step_wire.read_u32(unread)?.0),
                key: CellWord::from(self.step_wire.read_u64(unread)?.0),
            },
            2_u8 => {
                let column = ColumnNumber::from(self.step_wire.read_u32(unread)?.0);
                let header = self.step_wire.read_vec_header(unread)?;
                let mut words = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    words.push(SnapshotWord(self.step_wire.read_u64(unread)?.0));
                }
                CandidatesSnapshot::Member {
                    column,
                    keys: WordList(words),
                }
            }
            3_u8 => CandidatesSnapshot::Pair {
                left: ColumnNumber::from(self.step_wire.read_u32(unread)?.0),
                right: ColumnNumber::from(self.step_wire.read_u32(unread)?.0),
            },
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let header = self.step_wire.read_vec_header(unread)?;
        let mut select_values = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            select_values.push(self.dec_scalar(unread, WireDepth(0_u8))?);
        }
        let select_condition = self.dec_scalar(unread, WireDepth(0_u8))?;
        let select_multiplicity = match self.step_wire.read_tag(unread)?.0 {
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
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    I: Instruments,
> StepCodecServicePort for StepCodecService<W, O, I>
{
    type Instruments = I;

    fn enc_profile(&self, encoded: &mut WireOwnedBytes, profile: &NodeProfileSnapshot) {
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
        self.step_wire.write_u8(encoded, WireU8(flags));
        self.step_wire
            .write_u16(encoded, WireU16(profile.subgraph_weight.0));
        let mult = match profile.multiplicity_blind {
            MultiplicityBlindnessSnapshot::Observing => 0_u8,
            MultiplicityBlindnessSnapshot::BlindDirectDedup => 1_u8,
            MultiplicityBlindnessSnapshot::Blind => 2_u8,
        };
        self.step_wire.write_tag(encoded, WireTag(mult));
        self.step_wire
            .write_u64(encoded, WireU64(profile.relation_deps_mask.0));
    }

    fn dec_profile(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<NodeProfileSnapshot, PackDecodeFault> {
        let flags = self.step_wire.read_u8(unread)?.0;
        if (flags & !PROFILE_FLAGS_MASK) != 0_u8 {
            return Err(PackDecodeFault::InvalidDomain);
        }
        let subgraph_weight = SubgraphWeightValue(self.step_wire.read_u16(unread)?.0);
        let multiplicity_blind = match self.step_wire.read_tag(unread)?.0 {
            0_u8 => MultiplicityBlindnessSnapshot::Observing,
            1_u8 => MultiplicityBlindnessSnapshot::BlindDirectDedup,
            2_u8 => MultiplicityBlindnessSnapshot::Blind,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let relation_deps_mask = RelationDepsMask(self.step_wire.read_u64(unread)?.0);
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
        self.operators.enc_operator_name(encoded, step.operator);
        match &step.payload {
            BoundOperationSnapshot::Read => self.step_wire.write_tag(encoded, WireTag(0_u8)),
            BoundOperationSnapshot::Pattern(res) => {
                self.step_wire.write_tag(encoded, WireTag(1_u8));
                match res {
                    Ok(id) => {
                        self.step_wire.write_tag(encoded, WireTag(0_u8));
                        self.step_wire.write_u32(encoded, WireU32(id.0));
                    }
                    Err(fault) => {
                        self.step_wire.write_tag(encoded, WireTag(1_u8));
                        self.operators.enc_fault(encoded, fault);
                    }
                }
            }
            BoundOperationSnapshot::Select(sel) => {
                self.step_wire.write_tag(encoded, WireTag(2_u8));
                self.instruments.measure(
                    concat!(module_path!(), stringify!(::enc_selection)).into(),
                    || {
                        self.enc_selection(encoded, sel);
                    },
                );
            }
            BoundOperationSnapshot::Ranks(res) => {
                self.step_wire.write_tag(encoded, WireTag(3_u8));
                match res {
                    Ok(pairs) => {
                        self.step_wire.write_tag(encoded, WireTag(0_u8));
                        self.step_wire.write_len(encoded, WireLen(pairs.len()));
                        for pair in pairs {
                            self.step_wire
                                .write_bytes(encoded, WireBytes(&pair.spelling.0));
                            self.step_wire
                                .write_u64(encoded, WireU64(u64::from(pair.word)));
                        }
                    }
                    Err(fault) => {
                        self.step_wire.write_tag(encoded, WireTag(1_u8));
                        self.operators.enc_fault(encoded, fault);
                    }
                }
            }
            BoundOperationSnapshot::Columns(cols) => {
                self.step_wire.write_tag(encoded, WireTag(4_u8));
                self.step_wire.write_len(encoded, WireLen(cols.len()));
                for &col in cols {
                    self.step_wire.write_u32(encoded, WireU32(u32::from(col)));
                }
            }
            BoundOperationSnapshot::Rows(rows) => {
                self.step_wire.write_tag(encoded, WireTag(5_u8));
                self.step_wire.write_len(encoded, WireLen(rows.len()));
                for row in rows {
                    self.step_wire.write_len(encoded, WireLen(row.len()));
                    for &id in row {
                        self.step_wire.write_u32(encoded, WireU32(u32::from(id)));
                    }
                }
            }
        }
        let scope_tag = match step.recipe_scope {
            RecipeScopeSnapshot::Graph => 0_u8,
            RecipeScopeSnapshot::Worker => 1_u8,
        };
        self.step_wire.write_tag(encoded, WireTag(scope_tag));
    }

    fn dec_prepared_step(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PreparedStepSnapshot, PackDecodeFault> {
        let operator = self.operators.dec_operator_name(unread)?;
        let payload = match self.step_wire.read_tag(unread)?.0 {
            0_u8 => BoundOperationSnapshot::Read,
            1_u8 => BoundOperationSnapshot::Pattern(match self.step_wire.read_tag(unread)?.0 {
                0_u8 => Ok(RegexPoolId(self.step_wire.read_u32(unread)?.0)),
                1_u8 => Err(self.operators.dec_fault(unread)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            }),
            2_u8 => BoundOperationSnapshot::Select(self.dec_selection(unread)?),
            3_u8 => BoundOperationSnapshot::Ranks(match self.step_wire.read_tag(unread)?.0 {
                0_u8 => {
                    let header = self.step_wire.read_vec_header(unread)?;
                    let mut pairs = Vec::with_capacity(header.prealloc.0);
                    for _ in 0..header.count.0 {
                        pairs.push(RankMappingSnapshot {
                            spelling: SnapshotBytes(self.step_wire.read_bytes(unread)?.0),
                            word: CellWord::from(self.step_wire.read_u64(unread)?.0),
                        });
                    }
                    Ok(pairs)
                }
                1_u8 => Err(self.operators.dec_fault(unread)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            }),
            4_u8 => {
                let header = self.step_wire.read_vec_header(unread)?;
                let mut cols = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    cols.push(ColumnNumber::from(self.step_wire.read_u32(unread)?.0));
                }
                BoundOperationSnapshot::Columns(cols)
            }
            5_u8 => {
                let row_header = self.step_wire.read_vec_header(unread)?;
                let mut rows = Vec::with_capacity(row_header.prealloc.0);
                for _ in 0..row_header.count.0 {
                    let id_header = self.step_wire.read_vec_header(unread)?;
                    let mut row = Vec::with_capacity(id_header.prealloc.0);
                    for _ in 0..id_header.count.0 {
                        row.push(TextId::from(self.step_wire.read_u32(unread)?.0));
                    }
                    rows.push(row);
                }
                BoundOperationSnapshot::Rows(rows)
            }
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let recipe_scope = match self.step_wire.read_tag(unread)?.0 {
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
