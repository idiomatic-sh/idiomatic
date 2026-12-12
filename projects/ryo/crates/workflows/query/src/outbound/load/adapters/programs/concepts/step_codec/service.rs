//! Direct binary wire encoding and decoding for [`PreparedStepSnapshot`] and [`ScalarSnapshot`].

use super::super::super::types::PackDecodeFault;
use super::super::operator_codec::service::{
    dec_cell_kind, dec_comparator, dec_fault, dec_function, dec_operator_name, enc_cell_kind,
    enc_comparator, enc_fault, enc_function, enc_operator_name,
};
use super::super::pack_wire::service::{
    descend_depth, read_bytes, read_i128, read_string, read_tag, read_u32, read_u64,
    read_u64_fixed, read_vec, write_bytes, write_i128, write_slice, write_str, write_tag,
    write_u32, write_u64, write_u64_fixed,
};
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

/// Write [`MembershipSnapshot`].
fn enc_membership(writer: &mut WireWriter, mode: MembershipSnapshot) {
    let tag = match mode {
        MembershipSnapshot::Inside => 0_u8,
        MembershipSnapshot::Outside => 1_u8,
        MembershipSnapshot::OutsidePresent => 2_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read [`MembershipSnapshot`].
fn dec_membership(reader: &mut WireReader<'_>) -> Result<MembershipSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(MembershipSnapshot::Inside),
        1_u8 => Ok(MembershipSnapshot::Outside),
        2_u8 => Ok(MembershipSnapshot::OutsidePresent),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`OptionalFloatBits`].
fn enc_opt_float(writer: &mut WireWriter, value: OptionalFloatBits) {
    match value {
        OptionalFloatBits::Absent => write_tag(writer, WireTag(0_u8)),
        OptionalFloatBits::Bits(bits) => {
            write_tag(writer, WireTag(1_u8));
            write_u64_fixed(writer, WireU64(bits.0));
        }
    }
}

/// Read [`OptionalFloatBits`].
fn dec_opt_float(reader: &mut WireReader<'_>) -> Result<OptionalFloatBits, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(OptionalFloatBits::Absent),
        1_u8 => Ok(OptionalFloatBits::Bits(FloatBitPattern(
            read_u64_fixed(reader)?.0,
        ))),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`BoundPredicateSnapshot`].
fn enc_predicate(writer: &mut WireWriter, pred: &BoundPredicateSnapshot) {
    match pred {
        BoundPredicateSnapshot::Prefix(bytes) => {
            write_tag(writer, WireTag(0_u8));
            write_bytes(writer, WireBytes(&bytes.0));
        }
        BoundPredicateSnapshot::Suffix(bytes) => {
            write_tag(writer, WireTag(1_u8));
            write_bytes(writer, WireBytes(&bytes.0));
        }
        BoundPredicateSnapshot::Regex(id) => {
            write_tag(writer, WireTag(2_u8));
            write_u32(writer, WireU32(id.0));
        }
        BoundPredicateSnapshot::Globs(id) => {
            write_tag(writer, WireTag(3_u8));
            write_u32(writer, WireU32(id.0));
        }
        BoundPredicateSnapshot::Natural(text) => {
            write_tag(writer, WireTag(4_u8));
            write_str(writer, WireStr(text.as_ref()));
        }
        BoundPredicateSnapshot::Numeric(val) => {
            write_tag(writer, WireTag(5_u8));
            enc_opt_float(writer, *val);
        }
        BoundPredicateSnapshot::Finite(val) => {
            write_tag(writer, WireTag(6_u8));
            enc_opt_float(writer, *val);
        }
        BoundPredicateSnapshot::Successor(val) => {
            write_tag(writer, WireTag(7_u8));
            match val {
                OptionalSuccessor::Absent => write_tag(writer, WireTag(0_u8)),
                OptionalSuccessor::Value(num) => {
                    write_tag(writer, WireTag(1_u8));
                    write_i128(writer, WireI128(num.0));
                }
            }
        }
    }
}

/// Read [`BoundPredicateSnapshot`].
fn dec_predicate(reader: &mut WireReader<'_>) -> Result<BoundPredicateSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(BoundPredicateSnapshot::Prefix(SnapshotBytes(
            read_bytes(reader)?.0,
        ))),
        1_u8 => Ok(BoundPredicateSnapshot::Suffix(SnapshotBytes(
            read_bytes(reader)?.0,
        ))),
        2_u8 => Ok(BoundPredicateSnapshot::Regex(RegexPoolId(
            read_u32(reader)?.0,
        ))),
        3_u8 => Ok(BoundPredicateSnapshot::Globs(GlobPoolId(
            read_u32(reader)?.0,
        ))),
        4_u8 => Ok(BoundPredicateSnapshot::Natural(LiteralText::from(
            read_string(reader)?.0,
        ))),
        5_u8 => Ok(BoundPredicateSnapshot::Numeric(dec_opt_float(reader)?)),
        6_u8 => Ok(BoundPredicateSnapshot::Finite(dec_opt_float(reader)?)),
        7_u8 => {
            let val = match read_tag(reader)?.0 {
                0_u8 => OptionalSuccessor::Absent,
                1_u8 => OptionalSuccessor::Value(SuccessorValue(read_i128(reader)?.0)),
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            Ok(BoundPredicateSnapshot::Successor(val))
        }
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`ScalarSnapshot`].
fn enc_scalar(writer: &mut WireWriter, scalar: &ScalarSnapshot) {
    match scalar {
        ScalarSnapshot::Column(src, col, kind) => {
            write_tag(writer, WireTag(0_u8));
            write_u64(
                writer,
                WireU64(u64::try_from(usize::from(*src)).unwrap_or(u64::MAX)),
            );
            write_u32(writer, WireU32(u32::from(*col)));
            enc_cell_kind(writer, *kind);
        }
        ScalarSnapshot::Value(kind, word) => {
            write_tag(writer, WireTag(1_u8));
            enc_cell_kind(writer, *kind);
            write_u64(writer, WireU64(u64::from(*word)));
        }
        ScalarSnapshot::Compare(op, lhs, rhs) => {
            write_tag(writer, WireTag(2_u8));
            enc_comparator(writer, *op);
            enc_scalar(writer, lhs);
            enc_scalar(writer, rhs);
        }
        ScalarSnapshot::And(lhs, rhs) => {
            write_tag(writer, WireTag(3_u8));
            enc_scalar(writer, lhs);
            enc_scalar(writer, rhs);
        }
        ScalarSnapshot::Or(lhs, rhs) => {
            write_tag(writer, WireTag(4_u8));
            enc_scalar(writer, lhs);
            enc_scalar(writer, rhs);
        }
        ScalarSnapshot::Not(inner) => {
            write_tag(writer, WireTag(5_u8));
            enc_scalar(writer, inner);
        }
        ScalarSnapshot::Member(subj, items, mode) => {
            write_tag(writer, WireTag(6_u8));
            enc_scalar(writer, subj);
            write_slice(writer, items, enc_scalar);
            enc_membership(writer, *mode);
        }
        ScalarSnapshot::MemberSet(subj, kind, id, mode) => {
            write_tag(writer, WireTag(7_u8));
            enc_scalar(writer, subj);
            enc_cell_kind(writer, *kind);
            write_u32(writer, WireU32(id.0));
            enc_membership(writer, *mode);
        }
        ScalarSnapshot::Test(pred, subj) => {
            write_tag(writer, WireTag(8_u8));
            enc_predicate(writer, pred);
            enc_scalar(writer, subj);
        }
        ScalarSnapshot::RejectedPattern(pat, reason, args) => {
            write_tag(writer, WireTag(9_u8));
            write_str(writer, WireStr(pat.as_ref()));
            write_str(writer, WireStr(reason.as_ref()));
            write_slice(writer, args, enc_scalar);
        }
        ScalarSnapshot::Call(func, args) => {
            write_tag(writer, WireTag(10_u8));
            enc_function(writer, *func);
            write_slice(writer, args, enc_scalar);
        }
    }
}

/// Read [`ScalarSnapshot`] with bounded nesting depth.
fn dec_scalar(
    reader: &mut WireReader<'_>,
    depth: WireDepth,
) -> Result<ScalarSnapshot, PackDecodeFault> {
    let next = descend_depth(depth)?;
    match read_tag(reader)?.0 {
        0_u8 => {
            let raw = read_u64(reader)?.0;
            let src = usize::try_from(raw).map_err(|_err| PackDecodeFault::InvalidDomain)?;
            let col = ColumnNumber::from(read_u32(reader)?.0);
            let kind = dec_cell_kind(reader)?;
            Ok(ScalarSnapshot::Column(SourceOrdinal::from(src), col, kind))
        }
        1_u8 => Ok(ScalarSnapshot::Value(
            dec_cell_kind(reader)?,
            CellWord::from(read_u64(reader)?.0),
        )),
        2_u8 => Ok(ScalarSnapshot::Compare(
            dec_comparator(reader)?,
            Box::new(dec_scalar(reader, next)?),
            Box::new(dec_scalar(reader, next)?),
        )),
        3_u8 => Ok(ScalarSnapshot::And(
            Box::new(dec_scalar(reader, next)?),
            Box::new(dec_scalar(reader, next)?),
        )),
        4_u8 => Ok(ScalarSnapshot::Or(
            Box::new(dec_scalar(reader, next)?),
            Box::new(dec_scalar(reader, next)?),
        )),
        5_u8 => Ok(ScalarSnapshot::Not(Box::new(dec_scalar(reader, next)?))),
        6_u8 => Ok(ScalarSnapshot::Member(
            Box::new(dec_scalar(reader, next)?),
            read_vec(reader, |cur| dec_scalar(cur, next))?,
            dec_membership(reader)?,
        )),
        7_u8 => Ok(ScalarSnapshot::MemberSet(
            Box::new(dec_scalar(reader, next)?),
            dec_cell_kind(reader)?,
            SymbolSetPoolId(read_u32(reader)?.0),
            dec_membership(reader)?,
        )),
        8_u8 => Ok(ScalarSnapshot::Test(
            dec_predicate(reader)?,
            Box::new(dec_scalar(reader, next)?),
        )),
        9_u8 => Ok(ScalarSnapshot::RejectedPattern(
            LiteralText::from(read_string(reader)?.0),
            RegexReason::from(read_string(reader)?.0),
            read_vec(reader, |cur| dec_scalar(cur, next))?,
        )),
        10_u8 => Ok(ScalarSnapshot::Call(
            dec_function(reader)?,
            read_vec(reader, |cur| dec_scalar(cur, next))?,
        )),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`SelectionSnapshot`].
fn enc_selection(writer: &mut WireWriter, sel: &SelectionSnapshot) {
    match &sel.select_admission {
        OptionalAdmission::Absent => write_tag(writer, WireTag(0_u8)),
        OptionalAdmission::Fault(fault) => {
            write_tag(writer, WireTag(1_u8));
            enc_fault(writer, fault);
        }
    }
    match &sel.select_candidates {
        CandidatesSnapshot::All => write_tag(writer, WireTag(0_u8)),
        CandidatesSnapshot::Literal { column, key } => {
            write_tag(writer, WireTag(1_u8));
            write_u32(writer, WireU32(u32::from(*column)));
            write_u64(writer, WireU64(u64::from(*key)));
        }
        CandidatesSnapshot::Member { column, keys } => {
            write_tag(writer, WireTag(2_u8));
            write_u32(writer, WireU32(u32::from(*column)));
            write_slice(writer, &keys.0, |buf, word| {
                write_u64(buf, WireU64(word.0));
            });
        }
        CandidatesSnapshot::Pair { left, right } => {
            write_tag(writer, WireTag(3_u8));
            write_u32(writer, WireU32(u32::from(*left)));
            write_u32(writer, WireU32(u32::from(*right)));
        }
    }
    write_slice(writer, &sel.select_values, enc_scalar);
    enc_scalar(writer, &sel.select_condition);
    let mult_tag = match sel.select_multiplicity {
        MultiplicitySnapshot::All => 0_u8,
        MultiplicitySnapshot::Distinct => 1_u8,
    };
    write_tag(writer, WireTag(mult_tag));
}

/// Read [`SelectionSnapshot`].
fn dec_selection(reader: &mut WireReader<'_>) -> Result<SelectionSnapshot, PackDecodeFault> {
    let select_admission = match read_tag(reader)?.0 {
        0_u8 => OptionalAdmission::Absent,
        1_u8 => OptionalAdmission::Fault(Box::new(dec_fault(reader)?)),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let select_candidates = match read_tag(reader)?.0 {
        0_u8 => CandidatesSnapshot::All,
        1_u8 => CandidatesSnapshot::Literal {
            column: ColumnNumber::from(read_u32(reader)?.0),
            key: CellWord::from(read_u64(reader)?.0),
        },
        2_u8 => CandidatesSnapshot::Member {
            column: ColumnNumber::from(read_u32(reader)?.0),
            keys: WordList(read_vec(reader, |cur| Ok(SnapshotWord(read_u64(cur)?.0)))?),
        },
        3_u8 => CandidatesSnapshot::Pair {
            left: ColumnNumber::from(read_u32(reader)?.0),
            right: ColumnNumber::from(read_u32(reader)?.0),
        },
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let select_values = read_vec(reader, |cur| dec_scalar(cur, WireDepth(0_u8)))?;
    let select_condition = dec_scalar(reader, WireDepth(0_u8))?;
    let select_multiplicity = match read_tag(reader)?.0 {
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

/// Binding writer for a node with a prepared recipe.
#[derive(Debug)]
pub(crate) struct StepEncoder<I> {
    /// Root load recorder.
    instruments: I,
}

impl<I: instrumentation::Instruments> StepEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Write [`PreparedStepSnapshot`].
    pub(crate) fn enc_prepared_step(&self, writer: &mut WireWriter, step: &PreparedStepSnapshot) {
        enc_operator_name(writer, step.operator);
        match &step.payload {
            BoundOperationSnapshot::Read => write_tag(writer, WireTag(0_u8)),
            BoundOperationSnapshot::Pattern(res) => {
                write_tag(writer, WireTag(1_u8));
                match res {
                    Ok(id) => {
                        write_tag(writer, WireTag(0_u8));
                        write_u32(writer, WireU32(id.0));
                    }
                    Err(fault) => {
                        write_tag(writer, WireTag(1_u8));
                        enc_fault(writer, fault);
                    }
                }
            }
            BoundOperationSnapshot::Select(sel) => {
                write_tag(writer, WireTag(2_u8));
                self.instruments.measure(
                    concat!(module_path!(), stringify!(::enc_selection)).into(),
                    || {
                        enc_selection(writer, sel);
                    },
                );
            }
            BoundOperationSnapshot::Ranks(res) => {
                write_tag(writer, WireTag(3_u8));
                match res {
                    Ok(pairs) => {
                        write_tag(writer, WireTag(0_u8));
                        write_slice(writer, pairs, |buf, pair| {
                            write_bytes(buf, WireBytes(&pair.spelling.0));
                            write_u64(buf, WireU64(u64::from(pair.word)));
                        });
                    }
                    Err(fault) => {
                        write_tag(writer, WireTag(1_u8));
                        enc_fault(writer, fault);
                    }
                }
            }
            BoundOperationSnapshot::Columns(cols) => {
                write_tag(writer, WireTag(4_u8));
                write_slice(writer, cols, |buf, &col| {
                    write_u32(buf, WireU32(u32::from(col)));
                });
            }
            BoundOperationSnapshot::Rows(rows) => {
                write_tag(writer, WireTag(5_u8));
                write_slice(writer, rows, |buf, row| {
                    write_slice(buf, row, |inner, &id| {
                        write_u32(inner, WireU32(u32::from(id)));
                    });
                });
            }
        }
        let scope_tag = match step.recipe_scope {
            RecipeScopeSnapshot::Graph => 0_u8,
            RecipeScopeSnapshot::Worker => 1_u8,
        };
        write_tag(writer, WireTag(scope_tag));
    }
}

/// Read [`PreparedStepSnapshot`].
pub(crate) fn dec_prepared_step(
    reader: &mut WireReader<'_>,
) -> Result<PreparedStepSnapshot, PackDecodeFault> {
    let operator = dec_operator_name(reader)?;
    let payload = match read_tag(reader)?.0 {
        0_u8 => BoundOperationSnapshot::Read,
        1_u8 => BoundOperationSnapshot::Pattern(match read_tag(reader)?.0 {
            0_u8 => Ok(RegexPoolId(read_u32(reader)?.0)),
            1_u8 => Err(dec_fault(reader)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        }),
        2_u8 => BoundOperationSnapshot::Select(dec_selection(reader)?),
        3_u8 => BoundOperationSnapshot::Ranks(match read_tag(reader)?.0 {
            0_u8 => Ok(read_vec(reader, |cur| {
                Ok(RankMappingSnapshot {
                    spelling: SnapshotBytes(read_bytes(cur)?.0),
                    word: CellWord::from(read_u64(cur)?.0),
                })
            })?),
            1_u8 => Err(dec_fault(reader)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        }),
        4_u8 => BoundOperationSnapshot::Columns(read_vec(reader, |cur| {
            Ok(ColumnNumber::from(read_u32(cur)?.0))
        })?),
        5_u8 => BoundOperationSnapshot::Rows(read_vec(reader, |cur| {
            read_vec(cur, |inner| Ok(TextId::from(read_u32(inner)?.0)))
        })?),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let recipe_scope = match read_tag(reader)?.0 {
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
