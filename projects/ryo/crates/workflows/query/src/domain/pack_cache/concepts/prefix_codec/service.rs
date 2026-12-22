//! Direct binary wire encoding and decoding for [`SyntaxPrefixSnapshot`].

use super::super::super::types::PackDecodeFault;
use super::super::operator_codec::interface::OperatorCodecServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireLen, WireOwnedBytes, WireTag, WireU8, WireU32, WireU64,
};
use super::super::prefix_pattern_codec::interface::PrefixPatternCodecServicePort;
use super::interface::PrefixCodecServicePort;
use instrumentation::Instruments;
use ryo_operators::snapshot::schema::{
    BytePredicateSnapshot, ChildCountIndex, GlobPoolId, MatcherIndex, MatcherPlanSnapshot,
    OptionalEdges, OptionalMatcherIndex, OptionalNodeBinding, PatternRegIndex, PrefixDedupSnapshot,
    PrefixFingerprintValue, PrefixMatcherSnapshot, PrefixMaterializeModeSnapshot,
    PrefixNodeBindingSnapshot, PrefixOutColSnapshot, PrefixPhysicalColSnapshot, PrefixTextIndex,
    RegexPoolId, SnapshotBytes, SyntaxPrefixSnapshot, UnionBranchSnapshot,
};
use ryo_operators::steps::types::RelationInput;
use ryo_table::table::types::CellWord;

/// [`PrefixCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct PrefixCodecService<I, PrefixPoolFormat> {
    /// Recorder supplied by the composition root.
    instruments: I,
    /// Pool format.
    format: PrefixPoolFormat,
}
/// Wire format.
#[derive(Clone)]
pub(super) struct PrefixWireFormat<W, O> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
}
/// Pool format.
#[derive(Clone)]
pub(super) struct PrefixPoolFormat<PrefixWireFormat, F> {
    /// Wire format.
    encoding: PrefixWireFormat,
    /// Nested matcher conditions and tree patterns.
    patterns: F,
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    F: PrefixPatternCodecServicePort<Instruments = I>,
    I: Instruments,
> PrefixCodecService<I, PrefixPoolFormat<PrefixWireFormat<W, O>, F>>
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(wire: W, operators: O, patterns: F, instruments: I) -> Self {
        Self {
            instruments,
            format: PrefixPoolFormat {
                encoding: PrefixWireFormat { wire, operators },
                patterns,
            },
        }
    }

    /// Write [`PrefixOutColSnapshot`].
    fn enc_out_col(&self, encoded: &mut WireOwnedBytes, col: &PrefixOutColSnapshot) {
        let wire = &self.format.encoding.wire;
        match *col {
            PrefixOutColSnapshot::Tree(reg, phys) => {
                wire.write_tag(encoded, WireTag(0_u8));
                wire.write_u8(encoded, WireU8(reg.0));
                let phys_tag = match phys {
                    PrefixPhysicalColSnapshot::Id => 0_u8,
                    PrefixPhysicalColSnapshot::Kind => 1_u8,
                    PrefixPhysicalColSnapshot::Field => 2_u8,
                    PrefixPhysicalColSnapshot::Ordinal => 3_u8,
                    PrefixPhysicalColSnapshot::Text => 4_u8,
                    PrefixPhysicalColSnapshot::Span => 5_u8,
                    PrefixPhysicalColSnapshot::File => 6_u8,
                };
                wire.write_tag(encoded, WireTag(phys_tag));
            }
            PrefixOutColSnapshot::Const(kind, word) => {
                wire.write_tag(encoded, WireTag(1_u8));
                self.format.encoding.operators.enc_cell_kind(encoded, kind);
                wire.write_u64(encoded, WireU64(u64::from(word)));
            }
            PrefixOutColSnapshot::ConstText(id) => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixOutColSnapshot::ChildCount(reg, idx) => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_u8(encoded, WireU8(reg.0));
                wire.write_u8(encoded, WireU8(idx.0));
            }
        }
    }

    /// Read [`PrefixOutColSnapshot`].
    fn dec_out_col(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixOutColSnapshot, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        match wire.read_tag(unread)?.0 {
            0_u8 => {
                let reg = PatternRegIndex(wire.read_u8(unread)?.0);
                let phys = match wire.read_tag(unread)?.0 {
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
                self.format.encoding.operators.dec_cell_kind(unread)?,
                CellWord::from(wire.read_u64(unread)?.0),
            )),
            2_u8 => Ok(PrefixOutColSnapshot::ConstText(PrefixTextIndex(
                wire.read_u32(unread)?.0,
            ))),
            3_u8 => Ok(PrefixOutColSnapshot::ChildCount(
                PatternRegIndex(wire.read_u8(unread)?.0),
                ChildCountIndex(wire.read_u8(unread)?.0),
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PrefixDedupSnapshot`].
    fn enc_dedup(&self, encoded: &mut WireOwnedBytes, dedup: PrefixDedupSnapshot) {
        let tag = match dedup {
            PrefixDedupSnapshot::None => 0_u8,
            PrefixDedupSnapshot::Distinct => 1_u8,
        };
        self.format.encoding.wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`PrefixDedupSnapshot`].
    fn dec_dedup(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixDedupSnapshot, PackDecodeFault> {
        match self.format.encoding.wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixDedupSnapshot::None),
            1_u8 => Ok(PrefixDedupSnapshot::Distinct),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`BytePredicateSnapshot`].
    fn enc_byte_pred(&self, encoded: &mut WireOwnedBytes, pred: &BytePredicateSnapshot) {
        let wire = &self.format.encoding.wire;
        match pred {
            BytePredicateSnapshot::Eq(bytes) => {
                wire.write_tag(encoded, WireTag(0_u8));
                wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::Ne(bytes) => {
                wire.write_tag(encoded, WireTag(1_u8));
                wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::InSet(items) => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_len(encoded, WireLen(items.len()));
                for item in items {
                    wire.write_bytes(encoded, WireBytes(&item.0));
                }
            }
            BytePredicateSnapshot::NotInSet(items) => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_len(encoded, WireLen(items.len()));
                for item in items {
                    wire.write_bytes(encoded, WireBytes(&item.0));
                }
            }
            BytePredicateSnapshot::StartsWith(bytes) => {
                wire.write_tag(encoded, WireTag(4_u8));
                wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::EndsWith(bytes) => {
                wire.write_tag(encoded, WireTag(5_u8));
                wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::Regex(id) => {
                wire.write_tag(encoded, WireTag(6_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
            BytePredicateSnapshot::Glob(id) => {
                wire.write_tag(encoded, WireTag(7_u8));
                wire.write_u32(encoded, WireU32(id.0));
            }
        }
    }

    /// Read [`BytePredicateSnapshot`].
    fn dec_byte_pred(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<BytePredicateSnapshot, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(BytePredicateSnapshot::Eq(SnapshotBytes(
                wire.read_bytes(unread)?.0,
            ))),
            1_u8 => Ok(BytePredicateSnapshot::Ne(SnapshotBytes(
                wire.read_bytes(unread)?.0,
            ))),
            2_u8 => {
                let header = wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    items.push(SnapshotBytes(wire.read_bytes(unread)?.0));
                }
                Ok(BytePredicateSnapshot::InSet(items))
            }
            3_u8 => {
                let header = wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    items.push(SnapshotBytes(wire.read_bytes(unread)?.0));
                }
                Ok(BytePredicateSnapshot::NotInSet(items))
            }
            4_u8 => Ok(BytePredicateSnapshot::StartsWith(SnapshotBytes(
                wire.read_bytes(unread)?.0,
            ))),
            5_u8 => Ok(BytePredicateSnapshot::EndsWith(SnapshotBytes(
                wire.read_bytes(unread)?.0,
            ))),
            6_u8 => Ok(BytePredicateSnapshot::Regex(RegexPoolId(
                wire.read_u32(unread)?.0,
            ))),
            7_u8 => Ok(BytePredicateSnapshot::Glob(GlobPoolId(
                wire.read_u32(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Read one [`PrefixMatcherSnapshot`].
    fn dec_matcher(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixMatcherSnapshot, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let wire = &self.format.encoding.wire;
        let patterns = &self.format.patterns;
        let tree_relation = RelationInput::from(wire.read_u32(unread)?.0);
        let edges_input = match wire.read_tag(unread)?.0 {
            0_u8 => OptionalEdges::Absent,
            1_u8 => OptionalEdges::Relation(RelationInput::from(wire.read_u32(unread)?.0)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let matcher_plan = match wire.read_tag(unread)?.0 {
            0_u8 => MatcherPlanSnapshot::SingleNode {
                required_kinds: patterns.dec_words(unread)?.0,
                condition: patterns.dec_cond(unread)?,
                reads_base_text: operators.dec_presence(unread)?,
                needs_text: operators.dec_presence(unread)?,
                needs_span: operators.dec_presence(unread)?,
            },
            1_u8 => MatcherPlanSnapshot::TreePattern(Box::new(patterns.dec_tree_pattern(unread)?)),
            2_u8 => {
                let branch_header = wire.read_vec_header(unread)?;
                let mut branches = Vec::with_capacity(branch_header.prealloc.0);
                for _ in 0..branch_header.count.0 {
                    let branch_matcher = MatcherIndex(wire.read_u32(unread)?.0);
                    let out_header = wire.read_vec_header(unread)?;
                    let mut branch_output = Vec::with_capacity(out_header.prealloc.0);
                    for _ in 0..out_header.count.0 {
                        branch_output.push(self.dec_out_col(unread)?);
                    }
                    let branch_dedup = self.dec_dedup(unread)?;
                    branches.push(UnionBranchSnapshot {
                        branch_matcher,
                        branch_output,
                        branch_dedup,
                    });
                }
                MatcherPlanSnapshot::Union(branches)
            }
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(PrefixMatcherSnapshot {
            tree_relation,
            edges_input,
            matcher_plan,
        })
    }

    /// Read one [`OptionalNodeBinding`].
    fn dec_node_binding(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OptionalNodeBinding, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(OptionalNodeBinding::Absent),
            1_u8 => {
                let bound_matcher = MatcherIndex(wire.read_u32(unread)?.0);
                let out_header = wire.read_vec_header(unread)?;
                let mut bound_output = Vec::with_capacity(out_header.prealloc.0);
                for _ in 0..out_header.count.0 {
                    bound_output.push(self.dec_out_col(unread)?);
                }
                let bound_dedup = self.dec_dedup(unread)?;
                let bound_mode = match wire.read_tag(unread)?.0 {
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
        }
    }
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    F: PrefixPatternCodecServicePort<Instruments = I>,
    I: Instruments,
> PrefixCodecServicePort for PrefixCodecService<I, PrefixPoolFormat<PrefixWireFormat<W, O>, F>>
{
    type Instruments = I;

    fn enc_prefix(&self, encoded: &mut WireOwnedBytes, prefix: &SyntaxPrefixSnapshot) {
        let operators = &self.format.encoding.operators;
        let wire = &self.format.encoding.wire;
        let patterns = &self.format.patterns;
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_prefix)).into(),
            || {
                wire.write_u64_fixed(encoded, WireU64(prefix.prefix_fingerprint.0));
                patterns.enc_words(encoded, &prefix.kind_words);
                wire.write_len(encoded, WireLen(prefix.byte_predicates.len()));
                for item in &prefix.byte_predicates {
                    self.enc_byte_pred(encoded, item);
                }
                wire.write_len(encoded, WireLen(prefix.const_texts.len()));
                for text in &prefix.const_texts {
                    wire.write_bytes(encoded, WireBytes(&text.0));
                }
                wire.write_len(encoded, WireLen(prefix.matchers.len()));
                for matcher in &prefix.matchers {
                    wire.write_u32(encoded, WireU32(u32::from(matcher.tree_relation)));
                    match matcher.edges_input {
                        OptionalEdges::Absent => wire.write_tag(encoded, WireTag(0_u8)),
                        OptionalEdges::Relation(rel) => {
                            wire.write_tag(encoded, WireTag(1_u8));
                            wire.write_u32(encoded, WireU32(u32::from(rel)));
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
                            wire.write_tag(encoded, WireTag(0_u8));
                            patterns.enc_node_filter(encoded, required_kinds, condition);
                            operators.enc_presence(encoded, *reads_base_text);
                            operators.enc_presence(encoded, *needs_text);
                            operators.enc_presence(encoded, *needs_span);
                        }
                        MatcherPlanSnapshot::TreePattern(pat) => {
                            wire.write_tag(encoded, WireTag(1_u8));
                            patterns.enc_tree_pattern(encoded, pat);
                        }
                        MatcherPlanSnapshot::Union(branches) => {
                            wire.write_tag(encoded, WireTag(2_u8));
                            wire.write_len(encoded, WireLen(branches.len()));
                            for branch in branches {
                                wire.write_u32(encoded, WireU32(branch.branch_matcher.0));
                                wire.write_len(encoded, WireLen(branch.branch_output.len()));
                                for item in &branch.branch_output {
                                    self.enc_out_col(encoded, item);
                                }
                                self.enc_dedup(encoded, branch.branch_dedup);
                            }
                        }
                    }
                }
                wire.write_len(encoded, WireLen(prefix.node_bindings.len()));
                for entry in &prefix.node_bindings {
                    match entry {
                        OptionalNodeBinding::Absent => wire.write_tag(encoded, WireTag(0_u8)),
                        OptionalNodeBinding::Bound(binding) => {
                            wire.write_tag(encoded, WireTag(1_u8));
                            wire.write_u32(encoded, WireU32(binding.bound_matcher.0));
                            wire.write_len(encoded, WireLen(binding.bound_output.len()));
                            for item in &binding.bound_output {
                                self.enc_out_col(encoded, item);
                            }
                            self.enc_dedup(encoded, binding.bound_dedup);
                            let mode_tag = match binding.bound_mode {
                                PrefixMaterializeModeSnapshot::Direct => 0_u8,
                                PrefixMaterializeModeSnapshot::Fallback => 1_u8,
                            };
                            wire.write_tag(encoded, WireTag(mode_tag));
                        }
                    }
                }
                wire.write_len(encoded, WireLen(prefix.node_matchers.len()));
                for entry in &prefix.node_matchers {
                    match entry {
                        OptionalMatcherIndex::Absent => wire.write_tag(encoded, WireTag(0_u8)),
                        OptionalMatcherIndex::Matcher(id) => {
                            wire.write_tag(encoded, WireTag(1_u8));
                            wire.write_u32(encoded, WireU32(id.0));
                        }
                    }
                }
            },
        );
    }

    fn dec_prefix(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SyntaxPrefixSnapshot, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        let prefix_fingerprint = PrefixFingerprintValue(wire.read_u64_fixed(unread)?.0);
        let kind_words = self.format.patterns.dec_words(unread)?.0;
        let pred_header = wire.read_vec_header(unread)?;
        let mut byte_predicates = Vec::with_capacity(pred_header.prealloc.0);
        for _ in 0..pred_header.count.0 {
            byte_predicates.push(self.dec_byte_pred(unread)?);
        }
        let text_header = wire.read_vec_header(unread)?;
        let mut const_texts = Vec::with_capacity(text_header.prealloc.0);
        for _ in 0..text_header.count.0 {
            const_texts.push(SnapshotBytes(wire.read_bytes(unread)?.0));
        }
        let matcher_header = wire.read_vec_header(unread)?;
        let mut matchers = Vec::with_capacity(matcher_header.prealloc.0);
        for _ in 0..matcher_header.count.0 {
            matchers.push(self.dec_matcher(unread)?);
        }
        let binding_header = wire.read_vec_header(unread)?;
        let mut node_bindings = Vec::with_capacity(binding_header.prealloc.0);
        for _ in 0..binding_header.count.0 {
            node_bindings.push(self.dec_node_binding(unread)?);
        }
        let nm_header = wire.read_vec_header(unread)?;
        let mut node_matchers = Vec::with_capacity(nm_header.prealloc.0);
        for _ in 0..nm_header.count.0 {
            let entry = match wire.read_tag(unread)?.0 {
                0_u8 => OptionalMatcherIndex::Absent,
                1_u8 => OptionalMatcherIndex::Matcher(MatcherIndex(wire.read_u32(unread)?.0)),
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            node_matchers.push(entry);
        }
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
}
