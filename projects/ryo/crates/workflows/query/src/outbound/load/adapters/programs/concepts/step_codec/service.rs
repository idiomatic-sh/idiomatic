//! Direct binary wire encoding and decoding for [`PreparedStepSnapshot`] and [`ScalarSnapshot`].

use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireI128, WireReader, WireStr, WireTag, WireU32, WireU64, WireWriter,
};
use ryo_operators::{
    BoundOperationSnapshot, BoundPredicateSnapshot, CandidatesSnapshot, FloatBitPattern,
    GlobPoolId, LiteralText, MembershipSnapshot, MultiplicitySnapshot, OptionalAdmission,
    OptionalFloatBits, OptionalSuccessor, PreparedStepSnapshot, RankMappingSnapshot,
    RecipeScopeSnapshot, RegexPoolId, RegexReason, ScalarSnapshot, SelectionSnapshot,
    SnapshotBytes, SnapshotWord, SourceOrdinal, SuccessorValue, SymbolSetPoolId, WordList,
};
use ryo_symbols::TextId;
use ryo_table::{CellWord, ColumnNumber};

use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;

/// Checked wire codecs for prepared step recipes and scalar expressions.
pub(in crate::outbound::load) trait StepCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write [`PreparedStepSnapshot`].
    fn enc_prepared_step(&self, writer: &mut WireWriter, step: &PreparedStepSnapshot);
    /// Read [`PreparedStepSnapshot`].
    fn dec_prepared_step(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<PreparedStepSnapshot, PackDecodeFault>;
}

/// [`StepCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct StepCodecService<W, O, I> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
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
    pub(in crate::outbound::load) const fn new(wire: W, operators: O, instruments: I) -> Self {
        Self {
            wire,
            operators,
            instruments,
        }
    }

    /// Write [`MembershipSnapshot`].
    fn enc_membership(&self, writer: &mut WireWriter, mode: MembershipSnapshot) {
        let tag = match mode {
            MembershipSnapshot::Inside => 0_u8,
            MembershipSnapshot::Outside => 1_u8,
            MembershipSnapshot::OutsidePresent => 2_u8,
        };
        self.wire.write_tag(writer, WireTag(tag));
    }

    /// Read [`MembershipSnapshot`].
    fn dec_membership(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<MembershipSnapshot, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(MembershipSnapshot::Inside),
            1_u8 => Ok(MembershipSnapshot::Outside),
            2_u8 => Ok(MembershipSnapshot::OutsidePresent),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`OptionalFloatBits`].
    fn enc_opt_float(&self, writer: &mut WireWriter, value: OptionalFloatBits) {
        match value {
            OptionalFloatBits::Absent => self.wire.write_tag(writer, WireTag(0_u8)),
            OptionalFloatBits::Bits(bits) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_u64_fixed(writer, WireU64(bits.0));
            }
        }
    }

    /// Read [`OptionalFloatBits`].
    fn dec_opt_float(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<OptionalFloatBits, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(OptionalFloatBits::Absent),
            1_u8 => Ok(OptionalFloatBits::Bits(FloatBitPattern(
                self.wire.read_u64_fixed(reader)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`BoundPredicateSnapshot`].
    fn enc_predicate(&self, writer: &mut WireWriter, pred: &BoundPredicateSnapshot) {
        match pred {
            BoundPredicateSnapshot::Prefix(bytes) => {
                self.wire.write_tag(writer, WireTag(0_u8));
                self.wire.write_bytes(writer, WireBytes(&bytes.0));
            }
            BoundPredicateSnapshot::Suffix(bytes) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_bytes(writer, WireBytes(&bytes.0));
            }
            BoundPredicateSnapshot::Regex(id) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.wire.write_u32(writer, WireU32(id.0));
            }
            BoundPredicateSnapshot::Globs(id) => {
                self.wire.write_tag(writer, WireTag(3_u8));
                self.wire.write_u32(writer, WireU32(id.0));
            }
            BoundPredicateSnapshot::Natural(text) => {
                self.wire.write_tag(writer, WireTag(4_u8));
                self.wire.write_str(writer, WireStr(text.as_ref()));
            }
            BoundPredicateSnapshot::Numeric(val) => {
                self.wire.write_tag(writer, WireTag(5_u8));
                self.enc_opt_float(writer, *val);
            }
            BoundPredicateSnapshot::Finite(val) => {
                self.wire.write_tag(writer, WireTag(6_u8));
                self.enc_opt_float(writer, *val);
            }
            BoundPredicateSnapshot::Successor(val) => {
                self.wire.write_tag(writer, WireTag(7_u8));
                match val {
                    OptionalSuccessor::Absent => self.wire.write_tag(writer, WireTag(0_u8)),
                    OptionalSuccessor::Value(num) => {
                        self.wire.write_tag(writer, WireTag(1_u8));
                        self.wire.write_i128(writer, WireI128(num.0));
                    }
                }
            }
        }
    }

    /// Read [`BoundPredicateSnapshot`].
    fn dec_predicate(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<BoundPredicateSnapshot, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(BoundPredicateSnapshot::Prefix(SnapshotBytes(
                self.wire.read_bytes(reader)?.0,
            ))),
            1_u8 => Ok(BoundPredicateSnapshot::Suffix(SnapshotBytes(
                self.wire.read_bytes(reader)?.0,
            ))),
            2_u8 => Ok(BoundPredicateSnapshot::Regex(RegexPoolId(
                self.wire.read_u32(reader)?.0,
            ))),
            3_u8 => Ok(BoundPredicateSnapshot::Globs(GlobPoolId(
                self.wire.read_u32(reader)?.0,
            ))),
            4_u8 => Ok(BoundPredicateSnapshot::Natural(LiteralText::from(
                self.wire.read_string(reader)?.0,
            ))),
            5_u8 => Ok(BoundPredicateSnapshot::Numeric(self.dec_opt_float(reader)?)),
            6_u8 => Ok(BoundPredicateSnapshot::Finite(self.dec_opt_float(reader)?)),
            7_u8 => {
                let val = match self.wire.read_tag(reader)?.0 {
                    0_u8 => OptionalSuccessor::Absent,
                    1_u8 => {
                        OptionalSuccessor::Value(SuccessorValue(self.wire.read_i128(reader)?.0))
                    }
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                Ok(BoundPredicateSnapshot::Successor(val))
            }
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`ScalarSnapshot`].
    fn enc_scalar(&self, writer: &mut WireWriter, scalar: &ScalarSnapshot) {
        match scalar {
            ScalarSnapshot::Column(src, col, kind) => {
                self.wire.write_tag(writer, WireTag(0_u8));
                self.wire.write_u64(
                    writer,
                    WireU64(u64::try_from(usize::from(*src)).unwrap_or(u64::MAX)),
                );
                self.wire.write_u32(writer, WireU32(u32::from(*col)));
                self.operators.enc_cell_kind(writer, *kind);
            }
            ScalarSnapshot::Value(kind, word) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.operators.enc_cell_kind(writer, *kind);
                self.wire.write_u64(writer, WireU64(u64::from(*word)));
            }
            ScalarSnapshot::Compare(op, lhs, rhs) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.operators.enc_comparator(writer, *op);
                self.enc_scalar(writer, lhs);
                self.enc_scalar(writer, rhs);
            }
            ScalarSnapshot::And(lhs, rhs) => {
                self.wire.write_tag(writer, WireTag(3_u8));
                self.enc_scalar(writer, lhs);
                self.enc_scalar(writer, rhs);
            }
            ScalarSnapshot::Or(lhs, rhs) => {
                self.wire.write_tag(writer, WireTag(4_u8));
                self.enc_scalar(writer, lhs);
                self.enc_scalar(writer, rhs);
            }
            ScalarSnapshot::Not(inner) => {
                self.wire.write_tag(writer, WireTag(5_u8));
                self.enc_scalar(writer, inner);
            }
            ScalarSnapshot::Member(subj, items, mode) => {
                self.wire.write_tag(writer, WireTag(6_u8));
                self.enc_scalar(writer, subj);
                self.wire
                    .write_slice(writer, items, |buf, item| self.enc_scalar(buf, item));
                self.enc_membership(writer, *mode);
            }
            ScalarSnapshot::MemberSet(subj, kind, id, mode) => {
                self.wire.write_tag(writer, WireTag(7_u8));
                self.enc_scalar(writer, subj);
                self.operators.enc_cell_kind(writer, *kind);
                self.wire.write_u32(writer, WireU32(id.0));
                self.enc_membership(writer, *mode);
            }
            ScalarSnapshot::Test(pred, subj) => {
                self.wire.write_tag(writer, WireTag(8_u8));
                self.enc_predicate(writer, pred);
                self.enc_scalar(writer, subj);
            }
            ScalarSnapshot::RejectedPattern(pat, reason, args) => {
                self.wire.write_tag(writer, WireTag(9_u8));
                self.wire.write_str(writer, WireStr(pat.as_ref()));
                self.wire.write_str(writer, WireStr(reason.as_ref()));
                self.wire
                    .write_slice(writer, args, |buf, item| self.enc_scalar(buf, item));
            }
            ScalarSnapshot::Call(func, args) => {
                self.wire.write_tag(writer, WireTag(10_u8));
                self.operators.enc_function(writer, *func);
                self.wire
                    .write_slice(writer, args, |buf, item| self.enc_scalar(buf, item));
            }
        }
    }

    /// Read [`ScalarSnapshot`] with bounded nesting depth.
    fn dec_scalar(
        &self,
        reader: &mut WireReader<'_>,
        depth: WireDepth,
    ) -> Result<ScalarSnapshot, PackDecodeFault> {
        let next = self.wire.descend_depth(depth)?;
        match self.wire.read_tag(reader)?.0 {
            0_u8 => {
                let raw = self.wire.read_u64(reader)?.0;
                let src = usize::try_from(raw).map_err(|_err| PackDecodeFault::InvalidDomain)?;
                let col = ColumnNumber::from(self.wire.read_u32(reader)?.0);
                let kind = self.operators.dec_cell_kind(reader)?;
                Ok(ScalarSnapshot::Column(SourceOrdinal::from(src), col, kind))
            }
            1_u8 => Ok(ScalarSnapshot::Value(
                self.operators.dec_cell_kind(reader)?,
                CellWord::from(self.wire.read_u64(reader)?.0),
            )),
            2_u8 => Ok(ScalarSnapshot::Compare(
                self.operators.dec_comparator(reader)?,
                Box::new(self.dec_scalar(reader, next)?),
                Box::new(self.dec_scalar(reader, next)?),
            )),
            3_u8 => Ok(ScalarSnapshot::And(
                Box::new(self.dec_scalar(reader, next)?),
                Box::new(self.dec_scalar(reader, next)?),
            )),
            4_u8 => Ok(ScalarSnapshot::Or(
                Box::new(self.dec_scalar(reader, next)?),
                Box::new(self.dec_scalar(reader, next)?),
            )),
            5_u8 => Ok(ScalarSnapshot::Not(Box::new(
                self.dec_scalar(reader, next)?,
            ))),
            6_u8 => Ok(ScalarSnapshot::Member(
                Box::new(self.dec_scalar(reader, next)?),
                self.wire
                    .read_vec(reader, |cur| self.dec_scalar(cur, next))?,
                self.dec_membership(reader)?,
            )),
            7_u8 => Ok(ScalarSnapshot::MemberSet(
                Box::new(self.dec_scalar(reader, next)?),
                self.operators.dec_cell_kind(reader)?,
                SymbolSetPoolId(self.wire.read_u32(reader)?.0),
                self.dec_membership(reader)?,
            )),
            8_u8 => Ok(ScalarSnapshot::Test(
                self.dec_predicate(reader)?,
                Box::new(self.dec_scalar(reader, next)?),
            )),
            9_u8 => Ok(ScalarSnapshot::RejectedPattern(
                LiteralText::from(self.wire.read_string(reader)?.0),
                RegexReason::from(self.wire.read_string(reader)?.0),
                self.wire
                    .read_vec(reader, |cur| self.dec_scalar(cur, next))?,
            )),
            10_u8 => Ok(ScalarSnapshot::Call(
                self.operators.dec_function(reader)?,
                self.wire
                    .read_vec(reader, |cur| self.dec_scalar(cur, next))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`SelectionSnapshot`].
    fn enc_selection(&self, writer: &mut WireWriter, sel: &SelectionSnapshot) {
        match &sel.select_admission {
            OptionalAdmission::Absent => self.wire.write_tag(writer, WireTag(0_u8)),
            OptionalAdmission::Fault(fault) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.operators.enc_fault(writer, fault);
            }
        }
        match &sel.select_candidates {
            CandidatesSnapshot::All => self.wire.write_tag(writer, WireTag(0_u8)),
            CandidatesSnapshot::Literal { column, key } => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*column)));
                self.wire.write_u64(writer, WireU64(u64::from(*key)));
            }
            CandidatesSnapshot::Member { column, keys } => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*column)));
                self.wire.write_slice(writer, &keys.0, |buf, word| {
                    self.wire.write_u64(buf, WireU64(word.0));
                });
            }
            CandidatesSnapshot::Pair { left, right } => {
                self.wire.write_tag(writer, WireTag(3_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*left)));
                self.wire.write_u32(writer, WireU32(u32::from(*right)));
            }
        }
        self.wire
            .write_slice(writer, &sel.select_values, |buf, item| {
                self.enc_scalar(buf, item);
            });
        self.enc_scalar(writer, &sel.select_condition);
        let mult_tag = match sel.select_multiplicity {
            MultiplicitySnapshot::All => 0_u8,
            MultiplicitySnapshot::Distinct => 1_u8,
        };
        self.wire.write_tag(writer, WireTag(mult_tag));
    }

    /// Read [`SelectionSnapshot`].
    fn dec_selection(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<SelectionSnapshot, PackDecodeFault> {
        let select_admission = match self.wire.read_tag(reader)?.0 {
            0_u8 => OptionalAdmission::Absent,
            1_u8 => OptionalAdmission::Fault(Box::new(self.operators.dec_fault(reader)?)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let select_candidates = match self.wire.read_tag(reader)?.0 {
            0_u8 => CandidatesSnapshot::All,
            1_u8 => CandidatesSnapshot::Literal {
                column: ColumnNumber::from(self.wire.read_u32(reader)?.0),
                key: CellWord::from(self.wire.read_u64(reader)?.0),
            },
            2_u8 => CandidatesSnapshot::Member {
                column: ColumnNumber::from(self.wire.read_u32(reader)?.0),
                keys: WordList(
                    self.wire
                        .read_vec(reader, |cur| Ok(SnapshotWord(self.wire.read_u64(cur)?.0)))?,
                ),
            },
            3_u8 => CandidatesSnapshot::Pair {
                left: ColumnNumber::from(self.wire.read_u32(reader)?.0),
                right: ColumnNumber::from(self.wire.read_u32(reader)?.0),
            },
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let select_values = self
            .wire
            .read_vec(reader, |cur| self.dec_scalar(cur, WireDepth(0_u8)))?;
        let select_condition = self.dec_scalar(reader, WireDepth(0_u8))?;
        let select_multiplicity = match self.wire.read_tag(reader)?.0 {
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

    fn enc_prepared_step(&self, writer: &mut WireWriter, step: &PreparedStepSnapshot) {
        self.operators.enc_operator_name(writer, step.operator);
        match &step.payload {
            BoundOperationSnapshot::Read => self.wire.write_tag(writer, WireTag(0_u8)),
            BoundOperationSnapshot::Pattern(res) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                match res {
                    Ok(id) => {
                        self.wire.write_tag(writer, WireTag(0_u8));
                        self.wire.write_u32(writer, WireU32(id.0));
                    }
                    Err(fault) => {
                        self.wire.write_tag(writer, WireTag(1_u8));
                        self.operators.enc_fault(writer, fault);
                    }
                }
            }
            BoundOperationSnapshot::Select(sel) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.instruments.measure(
                    concat!(module_path!(), stringify!(::enc_selection)).into(),
                    || {
                        self.enc_selection(writer, sel);
                    },
                );
            }
            BoundOperationSnapshot::Ranks(res) => {
                self.wire.write_tag(writer, WireTag(3_u8));
                match res {
                    Ok(pairs) => {
                        self.wire.write_tag(writer, WireTag(0_u8));
                        self.wire.write_slice(writer, pairs, |buf, pair| {
                            self.wire.write_bytes(buf, WireBytes(&pair.spelling.0));
                            self.wire.write_u64(buf, WireU64(u64::from(pair.word)));
                        });
                    }
                    Err(fault) => {
                        self.wire.write_tag(writer, WireTag(1_u8));
                        self.operators.enc_fault(writer, fault);
                    }
                }
            }
            BoundOperationSnapshot::Columns(cols) => {
                self.wire.write_tag(writer, WireTag(4_u8));
                self.wire.write_slice(writer, cols, |buf, &col| {
                    self.wire.write_u32(buf, WireU32(u32::from(col)));
                });
            }
            BoundOperationSnapshot::Rows(rows) => {
                self.wire.write_tag(writer, WireTag(5_u8));
                self.wire.write_slice(writer, rows, |buf, row| {
                    self.wire.write_slice(buf, row, |inner, &id| {
                        self.wire.write_u32(inner, WireU32(u32::from(id)));
                    });
                });
            }
        }
        let scope_tag = match step.recipe_scope {
            RecipeScopeSnapshot::Graph => 0_u8,
            RecipeScopeSnapshot::Worker => 1_u8,
        };
        self.wire.write_tag(writer, WireTag(scope_tag));
    }

    fn dec_prepared_step(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<PreparedStepSnapshot, PackDecodeFault> {
        let operator = self.operators.dec_operator_name(reader)?;
        let payload = match self.wire.read_tag(reader)?.0 {
            0_u8 => BoundOperationSnapshot::Read,
            1_u8 => BoundOperationSnapshot::Pattern(match self.wire.read_tag(reader)?.0 {
                0_u8 => Ok(RegexPoolId(self.wire.read_u32(reader)?.0)),
                1_u8 => Err(self.operators.dec_fault(reader)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            }),
            2_u8 => BoundOperationSnapshot::Select(self.dec_selection(reader)?),
            3_u8 => BoundOperationSnapshot::Ranks(match self.wire.read_tag(reader)?.0 {
                0_u8 => Ok(self.wire.read_vec(reader, |cur| {
                    Ok(RankMappingSnapshot {
                        spelling: SnapshotBytes(self.wire.read_bytes(cur)?.0),
                        word: CellWord::from(self.wire.read_u64(cur)?.0),
                    })
                })?),
                1_u8 => Err(self.operators.dec_fault(reader)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            }),
            4_u8 => BoundOperationSnapshot::Columns(self.wire.read_vec(reader, |cur| {
                Ok(ColumnNumber::from(self.wire.read_u32(cur)?.0))
            })?),
            5_u8 => BoundOperationSnapshot::Rows(self.wire.read_vec(reader, |cur| {
                self.wire
                    .read_vec(cur, |inner| Ok(TextId::from(self.wire.read_u32(inner)?.0)))
            })?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let recipe_scope = match self.wire.read_tag(reader)?.0 {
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
