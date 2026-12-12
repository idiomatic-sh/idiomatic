//! Direct binary wire encoding and decoding for [`SyntaxPrefixSnapshot`].

use super::super::super::types::PackDecodeFault;
use super::super::operator_codec::service::{
    dec_cell_kind, dec_presence, enc_cell_kind, enc_presence,
};
use super::super::pack_wire::service::{
    read_bytes, read_tag, read_u8, read_u32, read_u64, read_u64_fixed, read_vec, write_bytes,
    write_len, write_slice, write_tag, write_u8, write_u32, write_u64, write_u64_fixed,
};
use super::super::pack_wire::types::{
    WireBytes, WireLen, WireReader, WireTag, WireU8, WireU32, WireU64, WireWriter,
};
use super::super::prefix_pattern_codec::service::NodeFilterEncoder;
use super::super::prefix_pattern_codec::service::{
    dec_cond, dec_tree_pattern, dec_words, enc_tree_pattern, enc_words,
};
use ryo_operators::{
    BytePredicateSnapshot, ChildCountIndex, GlobPoolId, MatcherIndex, MatcherPlanSnapshot,
    OptionalEdges, OptionalMatcherIndex, OptionalNodeBinding, PatternRegIndex, PrefixDedupSnapshot,
    PrefixFingerprintValue, PrefixMatcherSnapshot, PrefixMaterializeModeSnapshot,
    PrefixNodeBindingSnapshot, PrefixOutColSnapshot, PrefixPhysicalColSnapshot, PrefixTextIndex,
    RegexPoolId, RelationInput, SnapshotBytes, SyntaxPrefixSnapshot, UnionBranchSnapshot,
};
use ryo_table::CellWord;

/// Write [`PrefixOutColSnapshot`].
fn enc_out_col(writer: &mut WireWriter, col: &PrefixOutColSnapshot) {
    match *col {
        PrefixOutColSnapshot::Tree(reg, phys) => {
            write_tag(writer, WireTag(0_u8));
            write_u8(writer, WireU8(reg.0));
            let phys_tag = match phys {
                PrefixPhysicalColSnapshot::Id => 0_u8,
                PrefixPhysicalColSnapshot::Kind => 1_u8,
                PrefixPhysicalColSnapshot::Field => 2_u8,
                PrefixPhysicalColSnapshot::Ordinal => 3_u8,
                PrefixPhysicalColSnapshot::Text => 4_u8,
                PrefixPhysicalColSnapshot::Span => 5_u8,
                PrefixPhysicalColSnapshot::File => 6_u8,
            };
            write_tag(writer, WireTag(phys_tag));
        }
        PrefixOutColSnapshot::Const(kind, word) => {
            write_tag(writer, WireTag(1_u8));
            enc_cell_kind(writer, kind);
            write_u64(writer, WireU64(u64::from(word)));
        }
        PrefixOutColSnapshot::ConstText(id) => {
            write_tag(writer, WireTag(2_u8));
            write_u32(writer, WireU32(id.0));
        }
        PrefixOutColSnapshot::ChildCount(reg, idx) => {
            write_tag(writer, WireTag(3_u8));
            write_u8(writer, WireU8(reg.0));
            write_u8(writer, WireU8(idx.0));
        }
    }
}

/// Read [`PrefixOutColSnapshot`].
fn dec_out_col(reader: &mut WireReader<'_>) -> Result<PrefixOutColSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => {
            let reg = PatternRegIndex(read_u8(reader)?.0);
            let phys = match read_tag(reader)?.0 {
                0_u8 => PrefixPhysicalColSnapshot::Id,
                1_u8 => PrefixPhysicalColSnapshot::Kind,
                2_u8 => PrefixPhysicalColSnapshot::Field,
                3_u8 => PrefixPhysicalColSnapshot::Ordinal,
                4_u8 => PrefixPhysicalColSnapshot::Text,
                5_u8 => PrefixPhysicalColSnapshot::Span,
                6_u8 => PrefixPhysicalColSnapshot::File,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            Ok(PrefixOutColSnapshot::Tree(reg, phys))
        }
        1_u8 => Ok(PrefixOutColSnapshot::Const(
            dec_cell_kind(reader)?,
            CellWord::from(read_u64(reader)?.0),
        )),
        2_u8 => Ok(PrefixOutColSnapshot::ConstText(PrefixTextIndex(
            read_u32(reader)?.0,
        ))),
        3_u8 => Ok(PrefixOutColSnapshot::ChildCount(
            PatternRegIndex(read_u8(reader)?.0),
            ChildCountIndex(read_u8(reader)?.0),
        )),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`PrefixDedupSnapshot`].
fn enc_dedup(writer: &mut WireWriter, dedup: PrefixDedupSnapshot) {
    let tag = match dedup {
        PrefixDedupSnapshot::None => 0_u8,
        PrefixDedupSnapshot::Distinct => 1_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read [`PrefixDedupSnapshot`].
fn dec_dedup(reader: &mut WireReader<'_>) -> Result<PrefixDedupSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(PrefixDedupSnapshot::None),
        1_u8 => Ok(PrefixDedupSnapshot::Distinct),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`BytePredicateSnapshot`].
fn enc_byte_pred(writer: &mut WireWriter, pred: &BytePredicateSnapshot) {
    match pred {
        BytePredicateSnapshot::Eq(bytes) => {
            write_tag(writer, WireTag(0_u8));
            write_bytes(writer, WireBytes(&bytes.0));
        }
        BytePredicateSnapshot::Ne(bytes) => {
            write_tag(writer, WireTag(1_u8));
            write_bytes(writer, WireBytes(&bytes.0));
        }
        BytePredicateSnapshot::InSet(items) => {
            write_tag(writer, WireTag(2_u8));
            write_slice(writer, items, |buf, item| {
                write_bytes(buf, WireBytes(&item.0));
            });
        }
        BytePredicateSnapshot::NotInSet(items) => {
            write_tag(writer, WireTag(3_u8));
            write_slice(writer, items, |buf, item| {
                write_bytes(buf, WireBytes(&item.0));
            });
        }
        BytePredicateSnapshot::StartsWith(bytes) => {
            write_tag(writer, WireTag(4_u8));
            write_bytes(writer, WireBytes(&bytes.0));
        }
        BytePredicateSnapshot::EndsWith(bytes) => {
            write_tag(writer, WireTag(5_u8));
            write_bytes(writer, WireBytes(&bytes.0));
        }
        BytePredicateSnapshot::Regex(id) => {
            write_tag(writer, WireTag(6_u8));
            write_u32(writer, WireU32(id.0));
        }
        BytePredicateSnapshot::Glob(id) => {
            write_tag(writer, WireTag(7_u8));
            write_u32(writer, WireU32(id.0));
        }
    }
}

/// Read [`BytePredicateSnapshot`].
fn dec_byte_pred(reader: &mut WireReader<'_>) -> Result<BytePredicateSnapshot, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(BytePredicateSnapshot::Eq(SnapshotBytes(
            read_bytes(reader)?.0,
        ))),
        1_u8 => Ok(BytePredicateSnapshot::Ne(SnapshotBytes(
            read_bytes(reader)?.0,
        ))),
        2_u8 => Ok(BytePredicateSnapshot::InSet(read_vec(reader, |cur| {
            Ok(SnapshotBytes(read_bytes(cur)?.0))
        })?)),
        3_u8 => Ok(BytePredicateSnapshot::NotInSet(read_vec(reader, |cur| {
            Ok(SnapshotBytes(read_bytes(cur)?.0))
        })?)),
        4_u8 => Ok(BytePredicateSnapshot::StartsWith(SnapshotBytes(
            read_bytes(reader)?.0,
        ))),
        5_u8 => Ok(BytePredicateSnapshot::EndsWith(SnapshotBytes(
            read_bytes(reader)?.0,
        ))),
        6_u8 => Ok(BytePredicateSnapshot::Regex(RegexPoolId(
            read_u32(reader)?.0,
        ))),
        7_u8 => Ok(BytePredicateSnapshot::Glob(GlobPoolId(read_u32(reader)?.0))),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Prefix writer used by the prepared plan codec.
#[derive(Debug)]
pub(crate) struct PrefixEncoder<I> {
    /// Root load recorder.
    instruments: I,
    /// Encoder for filters.
    filters: NodeFilterEncoder<I>,
}

impl<I: instrumentation::Instruments> PrefixEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            filters: NodeFilterEncoder::new(instruments.clone()),
            instruments,
        }
    }

    /// Write [`SyntaxPrefixSnapshot`].
    pub(crate) fn enc_prefix(&self, writer: &mut WireWriter, prefix: &SyntaxPrefixSnapshot) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_prefix)).into(),
            || {
                write_u64_fixed(writer, WireU64(prefix.prefix_fingerprint.0));
                enc_words(writer, &prefix.kind_words);
                write_slice(writer, &prefix.byte_predicates, enc_byte_pred);
                write_slice(writer, &prefix.const_texts, |buf, text| {
                    write_bytes(buf, WireBytes(&text.0));
                });
                write_len(writer, WireLen(prefix.matchers.len()));
                for matcher in &prefix.matchers {
                    write_u32(writer, WireU32(u32::from(matcher.tree_relation)));
                    match matcher.edges_input {
                        OptionalEdges::Absent => write_tag(writer, WireTag(0_u8)),
                        OptionalEdges::Relation(rel) => {
                            write_tag(writer, WireTag(1_u8));
                            write_u32(writer, WireU32(u32::from(rel)));
                        }
                    }
                    match &matcher.matcher_plan {
                        MatcherPlanSnapshot::SingleNode {
                            required_kinds,
                            condition,
                            reads_base_text,
                            needs_text,
                            needs_span,
                        } => {
                            write_tag(writer, WireTag(0_u8));
                            self.filters
                                .enc_node_filter(writer, required_kinds, condition);
                            enc_presence(writer, *reads_base_text);
                            enc_presence(writer, *needs_text);
                            enc_presence(writer, *needs_span);
                        }
                        MatcherPlanSnapshot::TreePattern(pat) => {
                            write_tag(writer, WireTag(1_u8));
                            enc_tree_pattern(writer, pat);
                        }
                        MatcherPlanSnapshot::Union(branches) => {
                            write_tag(writer, WireTag(2_u8));
                            write_slice(writer, branches, |inner, branch| {
                                write_u32(inner, WireU32(branch.branch_matcher.0));
                                write_slice(inner, &branch.branch_output, enc_out_col);
                                enc_dedup(inner, branch.branch_dedup);
                            });
                        }
                    }
                }
                write_slice(writer, &prefix.node_bindings, |buf, entry| match entry {
                    OptionalNodeBinding::Absent => write_tag(buf, WireTag(0_u8)),
                    OptionalNodeBinding::Bound(binding) => {
                        write_tag(buf, WireTag(1_u8));
                        write_u32(buf, WireU32(binding.bound_matcher.0));
                        write_slice(buf, &binding.bound_output, enc_out_col);
                        enc_dedup(buf, binding.bound_dedup);
                        let mode_tag = match binding.bound_mode {
                            PrefixMaterializeModeSnapshot::Direct => 0_u8,
                            PrefixMaterializeModeSnapshot::Fallback => 1_u8,
                        };
                        write_tag(buf, WireTag(mode_tag));
                    }
                });
                write_slice(writer, &prefix.node_matchers, |buf, entry| match entry {
                    OptionalMatcherIndex::Absent => write_tag(buf, WireTag(0_u8)),
                    OptionalMatcherIndex::Matcher(id) => {
                        write_tag(buf, WireTag(1_u8));
                        write_u32(buf, WireU32(id.0));
                    }
                });
            },
        );
    }
}

/// Read [`SyntaxPrefixSnapshot`].
pub(crate) fn dec_prefix(
    reader: &mut WireReader<'_>,
) -> Result<SyntaxPrefixSnapshot, PackDecodeFault> {
    let prefix_fingerprint = PrefixFingerprintValue(read_u64_fixed(reader)?.0);
    let kind_words = dec_words(reader)?;
    let byte_predicates = read_vec(reader, dec_byte_pred)?;
    let const_texts = read_vec(reader, |cur| Ok(SnapshotBytes(read_bytes(cur)?.0)))?;
    let matchers = read_vec(reader, |cur| {
        let tree_relation = RelationInput::from(read_u32(cur)?.0);
        let edges_input = match read_tag(cur)?.0 {
            0_u8 => OptionalEdges::Absent,
            1_u8 => OptionalEdges::Relation(RelationInput::from(read_u32(cur)?.0)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let matcher_plan = match read_tag(cur)?.0 {
            0_u8 => MatcherPlanSnapshot::SingleNode {
                required_kinds: dec_words(cur)?,
                condition: dec_cond(cur)?,
                reads_base_text: dec_presence(cur)?,
                needs_text: dec_presence(cur)?,
                needs_span: dec_presence(cur)?,
            },
            1_u8 => MatcherPlanSnapshot::TreePattern(Box::new(dec_tree_pattern(cur)?)),
            2_u8 => MatcherPlanSnapshot::Union(read_vec(cur, |inner| {
                Ok(UnionBranchSnapshot {
                    branch_matcher: MatcherIndex(read_u32(inner)?.0),
                    branch_output: read_vec(inner, dec_out_col)?,
                    branch_dedup: dec_dedup(inner)?,
                })
            })?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(PrefixMatcherSnapshot {
            tree_relation,
            edges_input,
            matcher_plan,
        })
    })?;
    let node_bindings = read_vec(reader, |cur| match read_tag(cur)?.0 {
        0_u8 => Ok(OptionalNodeBinding::Absent),
        1_u8 => {
            let bound_matcher = MatcherIndex(read_u32(cur)?.0);
            let bound_output = read_vec(cur, dec_out_col)?;
            let bound_dedup = dec_dedup(cur)?;
            let bound_mode = match read_tag(cur)?.0 {
                0_u8 => PrefixMaterializeModeSnapshot::Direct,
                1_u8 => PrefixMaterializeModeSnapshot::Fallback,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            Ok(OptionalNodeBinding::Bound(PrefixNodeBindingSnapshot {
                bound_matcher,
                bound_output,
                bound_dedup,
                bound_mode,
            }))
        }
        _ => Err(PackDecodeFault::InvalidPayload),
    })?;
    let node_matchers = read_vec(reader, |cur| match read_tag(cur)?.0 {
        0_u8 => Ok(OptionalMatcherIndex::Absent),
        1_u8 => Ok(OptionalMatcherIndex::Matcher(MatcherIndex(
            read_u32(cur)?.0,
        ))),
        _ => Err(PackDecodeFault::InvalidPayload),
    })?;
    Ok(SyntaxPrefixSnapshot {
        prefix_fingerprint,
        kind_words,
        byte_predicates,
        const_texts,
        matchers,
        node_bindings,
        node_matchers,
    })
}
