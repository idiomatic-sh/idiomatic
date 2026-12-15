//! Direct binary wire encoding and decoding for [`SyntaxPrefixSnapshot`].

use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{
    WireBytes, WireLen, WireOwnedBytes, WireTag, WireU8, WireU32, WireU64,
};
use ryo_operators::{
    BytePredicateSnapshot, ChildCountIndex, GlobPoolId, MatcherIndex, MatcherPlanSnapshot,
    OptionalEdges, OptionalMatcherIndex, OptionalNodeBinding, PatternRegIndex, PrefixDedupSnapshot,
    PrefixFingerprintValue, PrefixMatcherSnapshot, PrefixMaterializeModeSnapshot,
    PrefixNodeBindingSnapshot, PrefixOutColSnapshot, PrefixPhysicalColSnapshot, PrefixTextIndex,
    RegexPoolId, RelationInput, SnapshotBytes, SyntaxPrefixSnapshot, UnionBranchSnapshot,
};
use ryo_table::table::types::CellWord;

use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;
use super::super::prefix_pattern_codec::service::PrefixPatternCodec;

/// Binary wire codec for [`ryo_operators::SyntaxPrefixSnapshot`].
pub(in crate::outbound::load) trait PrefixCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write [`SyntaxPrefixSnapshot`].
    fn enc_prefix(&self, encoded: &mut WireOwnedBytes, prefix: &SyntaxPrefixSnapshot);
    /// Read [`SyntaxPrefixSnapshot`].
    fn dec_prefix(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SyntaxPrefixSnapshot, PackDecodeFault>;
}

/// [`PrefixCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct PrefixCodecService<W, O, F, I> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
    /// Nested matcher conditions and tree patterns.
    patterns: F,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    F: PrefixPatternCodec<Instruments = I>,
    I: instrumentation::Instruments,
> PrefixCodecService<W, O, F, I>
{
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(
        wire: W,
        operators: O,
        patterns: F,
        instruments: I,
    ) -> Self {
        Self {
            wire,
            operators,
            patterns,
            instruments,
        }
    }

    /// Write [`PrefixOutColSnapshot`].
    fn enc_out_col(&self, encoded: &mut WireOwnedBytes, col: &PrefixOutColSnapshot) {
        match *col {
            PrefixOutColSnapshot::Tree(reg, phys) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.wire.write_u8(encoded, WireU8(reg.0));
                let phys_tag = match phys {
                    PrefixPhysicalColSnapshot::Id => 0_u8,
                    PrefixPhysicalColSnapshot::Kind => 1_u8,
                    PrefixPhysicalColSnapshot::Field => 2_u8,
                    PrefixPhysicalColSnapshot::Ordinal => 3_u8,
                    PrefixPhysicalColSnapshot::Text => 4_u8,
                    PrefixPhysicalColSnapshot::Span => 5_u8,
                    PrefixPhysicalColSnapshot::File => 6_u8,
                };
                self.wire.write_tag(encoded, WireTag(phys_tag));
            }
            PrefixOutColSnapshot::Const(kind, word) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.operators.enc_cell_kind(encoded, kind);
                self.wire.write_u64(encoded, WireU64(u64::from(word)));
            }
            PrefixOutColSnapshot::ConstText(id) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire.write_u32(encoded, WireU32(id.0));
            }
            PrefixOutColSnapshot::ChildCount(reg, idx) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.wire.write_u8(encoded, WireU8(reg.0));
                self.wire.write_u8(encoded, WireU8(idx.0));
            }
        }
    }

    /// Read [`PrefixOutColSnapshot`].
    fn dec_out_col(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixOutColSnapshot, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => {
                let reg = PatternRegIndex(self.wire.read_u8(unread)?.0);
                let phys = match self.wire.read_tag(unread)?.0 {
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
                self.operators.dec_cell_kind(unread)?,
                CellWord::from(self.wire.read_u64(unread)?.0),
            )),
            2_u8 => Ok(PrefixOutColSnapshot::ConstText(PrefixTextIndex(
                self.wire.read_u32(unread)?.0,
            ))),
            3_u8 => Ok(PrefixOutColSnapshot::ChildCount(
                PatternRegIndex(self.wire.read_u8(unread)?.0),
                ChildCountIndex(self.wire.read_u8(unread)?.0),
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
        self.wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`PrefixDedupSnapshot`].
    fn dec_dedup(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixDedupSnapshot, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(PrefixDedupSnapshot::None),
            1_u8 => Ok(PrefixDedupSnapshot::Distinct),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`BytePredicateSnapshot`].
    fn enc_byte_pred(&self, encoded: &mut WireOwnedBytes, pred: &BytePredicateSnapshot) {
        match pred {
            BytePredicateSnapshot::Eq(bytes) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::Ne(bytes) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::InSet(items) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire.write_slice(encoded, items, |buf, item| {
                    self.wire.write_bytes(buf, WireBytes(&item.0));
                });
            }
            BytePredicateSnapshot::NotInSet(items) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.wire.write_slice(encoded, items, |buf, item| {
                    self.wire.write_bytes(buf, WireBytes(&item.0));
                });
            }
            BytePredicateSnapshot::StartsWith(bytes) => {
                self.wire.write_tag(encoded, WireTag(4_u8));
                self.wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::EndsWith(bytes) => {
                self.wire.write_tag(encoded, WireTag(5_u8));
                self.wire.write_bytes(encoded, WireBytes(&bytes.0));
            }
            BytePredicateSnapshot::Regex(id) => {
                self.wire.write_tag(encoded, WireTag(6_u8));
                self.wire.write_u32(encoded, WireU32(id.0));
            }
            BytePredicateSnapshot::Glob(id) => {
                self.wire.write_tag(encoded, WireTag(7_u8));
                self.wire.write_u32(encoded, WireU32(id.0));
            }
        }
    }

    /// Read [`BytePredicateSnapshot`].
    fn dec_byte_pred(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<BytePredicateSnapshot, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(BytePredicateSnapshot::Eq(SnapshotBytes(
                self.wire.read_bytes(unread)?.0,
            ))),
            1_u8 => Ok(BytePredicateSnapshot::Ne(SnapshotBytes(
                self.wire.read_bytes(unread)?.0,
            ))),
            2_u8 => Ok(BytePredicateSnapshot::InSet(
                self.wire.read_vec(unread, |cur| {
                    Ok(SnapshotBytes(self.wire.read_bytes(cur)?.0))
                })?,
            )),
            3_u8 => Ok(BytePredicateSnapshot::NotInSet(
                self.wire.read_vec(unread, |cur| {
                    Ok(SnapshotBytes(self.wire.read_bytes(cur)?.0))
                })?,
            )),
            4_u8 => Ok(BytePredicateSnapshot::StartsWith(SnapshotBytes(
                self.wire.read_bytes(unread)?.0,
            ))),
            5_u8 => Ok(BytePredicateSnapshot::EndsWith(SnapshotBytes(
                self.wire.read_bytes(unread)?.0,
            ))),
            6_u8 => Ok(BytePredicateSnapshot::Regex(RegexPoolId(
                self.wire.read_u32(unread)?.0,
            ))),
            7_u8 => Ok(BytePredicateSnapshot::Glob(GlobPoolId(
                self.wire.read_u32(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    F: PrefixPatternCodec<Instruments = I>,
    I: instrumentation::Instruments,
> PrefixCodec for PrefixCodecService<W, O, F, I>
{
    type Instruments = I;

    fn enc_prefix(&self, encoded: &mut WireOwnedBytes, prefix: &SyntaxPrefixSnapshot) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_prefix)).into(),
            || {
                self.wire
                    .write_u64_fixed(encoded, WireU64(prefix.prefix_fingerprint.0));
                self.patterns.enc_words(encoded, &prefix.kind_words);
                self.wire
                    .write_slice(encoded, &prefix.byte_predicates, |buf, item| {
                        self.enc_byte_pred(buf, item);
                    });
                self.wire
                    .write_slice(encoded, &prefix.const_texts, |buf, text| {
                        self.wire.write_bytes(buf, WireBytes(&text.0));
                    });
                self.wire.write_len(encoded, WireLen(prefix.matchers.len()));
                for matcher in &prefix.matchers {
                    self.wire
                        .write_u32(encoded, WireU32(u32::from(matcher.tree_relation)));
                    match matcher.edges_input {
                        OptionalEdges::Absent => self.wire.write_tag(encoded, WireTag(0_u8)),
                        OptionalEdges::Relation(rel) => {
                            self.wire.write_tag(encoded, WireTag(1_u8));
                            self.wire.write_u32(encoded, WireU32(u32::from(rel)));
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
                            self.wire.write_tag(encoded, WireTag(0_u8));
                            self.patterns
                                .enc_node_filter(encoded, required_kinds, condition);
                            self.operators.enc_presence(encoded, *reads_base_text);
                            self.operators.enc_presence(encoded, *needs_text);
                            self.operators.enc_presence(encoded, *needs_span);
                        }
                        MatcherPlanSnapshot::TreePattern(pat) => {
                            self.wire.write_tag(encoded, WireTag(1_u8));
                            self.patterns.enc_tree_pattern(encoded, pat);
                        }
                        MatcherPlanSnapshot::Union(branches) => {
                            self.wire.write_tag(encoded, WireTag(2_u8));
                            self.wire.write_slice(encoded, branches, |inner, branch| {
                                self.wire.write_u32(inner, WireU32(branch.branch_matcher.0));
                                self.wire
                                    .write_slice(inner, &branch.branch_output, |buf, item| {
                                        self.enc_out_col(buf, item);
                                    });
                                self.enc_dedup(inner, branch.branch_dedup);
                            });
                        }
                    }
                }
                self.wire
                    .write_slice(encoded, &prefix.node_bindings, |buf, entry| match entry {
                        OptionalNodeBinding::Absent => self.wire.write_tag(buf, WireTag(0_u8)),
                        OptionalNodeBinding::Bound(binding) => {
                            self.wire.write_tag(buf, WireTag(1_u8));
                            self.wire.write_u32(buf, WireU32(binding.bound_matcher.0));
                            self.wire
                                .write_slice(buf, &binding.bound_output, |buf, item| {
                                    self.enc_out_col(buf, item);
                                });
                            self.enc_dedup(buf, binding.bound_dedup);
                            let mode_tag = match binding.bound_mode {
                                PrefixMaterializeModeSnapshot::Direct => 0_u8,
                                PrefixMaterializeModeSnapshot::Fallback => 1_u8,
                            };
                            self.wire.write_tag(buf, WireTag(mode_tag));
                        }
                    });
                self.wire
                    .write_slice(encoded, &prefix.node_matchers, |buf, entry| match entry {
                        OptionalMatcherIndex::Absent => self.wire.write_tag(buf, WireTag(0_u8)),
                        OptionalMatcherIndex::Matcher(id) => {
                            self.wire.write_tag(buf, WireTag(1_u8));
                            self.wire.write_u32(buf, WireU32(id.0));
                        }
                    });
            },
        );
    }

    fn dec_prefix(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SyntaxPrefixSnapshot, PackDecodeFault> {
        let prefix_fingerprint = PrefixFingerprintValue(self.wire.read_u64_fixed(unread)?.0);
        let kind_words = self.patterns.dec_words(unread)?;
        let byte_predicates = self.wire.read_vec(unread, |cur| self.dec_byte_pred(cur))?;
        let const_texts = self.wire.read_vec(unread, |cur| {
            Ok(SnapshotBytes(self.wire.read_bytes(cur)?.0))
        })?;
        let matchers = self.wire.read_vec(unread, |cur| {
            let tree_relation = RelationInput::from(self.wire.read_u32(cur)?.0);
            let edges_input = match self.wire.read_tag(cur)?.0 {
                0_u8 => OptionalEdges::Absent,
                1_u8 => OptionalEdges::Relation(RelationInput::from(self.wire.read_u32(cur)?.0)),
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let matcher_plan = match self.wire.read_tag(cur)?.0 {
                0_u8 => MatcherPlanSnapshot::SingleNode {
                    required_kinds: self.patterns.dec_words(cur)?,
                    condition: self.patterns.dec_cond(cur)?,
                    reads_base_text: self.operators.dec_presence(cur)?,
                    needs_text: self.operators.dec_presence(cur)?,
                    needs_span: self.operators.dec_presence(cur)?,
                },
                1_u8 => {
                    MatcherPlanSnapshot::TreePattern(Box::new(self.patterns.dec_tree_pattern(cur)?))
                }
                2_u8 => MatcherPlanSnapshot::Union(self.wire.read_vec(cur, |inner| {
                    Ok(UnionBranchSnapshot {
                        branch_matcher: MatcherIndex(self.wire.read_u32(inner)?.0),
                        branch_output: self.wire.read_vec(inner, |out| self.dec_out_col(out))?,
                        branch_dedup: self.dec_dedup(inner)?,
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
        let node_bindings = self
            .wire
            .read_vec(unread, |cur| match self.wire.read_tag(cur)?.0 {
                0_u8 => Ok(OptionalNodeBinding::Absent),
                1_u8 => {
                    let bound_matcher = MatcherIndex(self.wire.read_u32(cur)?.0);
                    let bound_output = self.wire.read_vec(cur, |cur| self.dec_out_col(cur))?;
                    let bound_dedup = self.dec_dedup(cur)?;
                    let bound_mode = match self.wire.read_tag(cur)?.0 {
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
        let node_matchers = self
            .wire
            .read_vec(unread, |cur| match self.wire.read_tag(cur)?.0 {
                0_u8 => Ok(OptionalMatcherIndex::Absent),
                1_u8 => Ok(OptionalMatcherIndex::Matcher(MatcherIndex(
                    self.wire.read_u32(cur)?.0,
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
}
