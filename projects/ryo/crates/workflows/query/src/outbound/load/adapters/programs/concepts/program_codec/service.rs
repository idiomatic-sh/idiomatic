//! Direct binary wire encoding and decoding for [`ProgramsSnapshot`].

use super::super::super::types::CallPool;
use super::super::super::types::{PackDecodeFault, PackFrameFault};
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireLen, WireOwnedBytes, WireStr, WireTag, WireU32,
};
use super::types::AdmissionTags;
use ryo_operators::{
    ColumnSet, HostedNumber, ObservationBindingId, PlanNodeId, RelationInput, RuleOrdinal,
};
use ryo_plan::partition::service::bytes as key_bytes;
use ryo_plan::{
    lower::types::{BindingNumber, EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit},
    partition::types::{
        Crossing, CrossingBound, CrossingKey, Cut, FileSlice, KeyBytes, NodeDemand, RuleCut,
        RuleSlice,
    },
};
use ryo_programs::{
    AdmittedRecordSnapshot, BindingNodesEntry, CompactCatalogSnapshot, CompactPlannedRuleSnapshot,
    LoadedRuleBindingSnapshot, OptionalRuleCut, OptionalSharedPlan, PlanLocationSnapshot,
    PlanPoolId, ProgramBase, ProgramsSnapshot, RuleCoverage, RuleIndexEntry,
    SharedLoadedPlanSnapshot, SnapshotStepIndex,
};
use ryo_relations::{catalog::types::NodeExtent, description::types::RelationName};
use ryo_symbols::intern::types::{DictionaryBytes, DictionarySnapshot, SlotEndOffset};
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::{schema::ColumnNumber, types::ColumnName};

use super::super::call_codec::service::CallCodec;
use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;
use super::super::prepared_codec::service::PreparedCodec;

use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort as SnapshotPrograms;
/// Binary wire codec for [`ryo_programs::ProgramsSnapshot`].
pub(in crate::outbound::load) trait ProgramCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Stable identifier for this binary payload layout.
    const PAYLOAD_VERSION: [u8; super::super::super::constants::VERSION_BYTES];
    /// Encode a refusal-free group and release the snapshot before framing.
    fn encode_programs_payload(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<WireOwnedBytes, PackFrameFault>;
    /// Decode a compact binary payload buffer directly into [`ProgramsSnapshot`], verifying exact
    /// consumption of every byte.
    fn decode_programs_payload(
        &self,
        raw: WireBytes<'_>,
    ) -> Result<ProgramsSnapshot, PackDecodeFault>;
}

/// [`ProgramCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct ProgramCodecService<W, O, L, D, X, I> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
    /// Logical and prepared operator calls.
    calls: L,
    /// Physical plans attached to this group.
    plans: D,
    /// Extracts the persistable representation of compiled programs.
    snapshots: X,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    L: CallCodec<Instruments = I>,
    D: PreparedCodec<Instruments = I>,
    X: SnapshotPrograms<Instruments = I> + Send + Sync,
    I: instrumentation::Instruments,
> ProgramCodecService<W, O, L, D, X, I>
{
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(
        wire: W,
        operators: O,
        calls: L,
        plans: D,
        snapshots: X,
        instruments: I,
    ) -> Self {
        Self {
            wire,
            operators,
            calls,
            plans,
            snapshots,
            instruments,
        }
    }

    /// Write [`NodeExtent`].
    fn enc_extent(&self, encoded: &mut WireOwnedBytes, extent: NodeExtent) {
        let tag = match extent {
            NodeExtent::Embedded => 0_u8,
            NodeExtent::Own => 1_u8,
        };
        self.wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`NodeExtent`].
    fn dec_extent(&self, unread: &mut WireBytes<'_>) -> Result<NodeExtent, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(NodeExtent::Embedded),
            1_u8 => Ok(NodeExtent::Own),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`CrossingKey`].
    fn enc_crossing_key(&self, encoded: &mut WireOwnedBytes, key: &CrossingKey) {
        self.wire.write_u32(encoded, WireU32(u32::from(key.column)));
        let raw: &[u8] = key_bytes(&key.text).into();
        self.wire.write_bytes(encoded, WireBytes(raw));
    }

    /// Read [`CrossingKey`].
    fn dec_crossing_key(&self, unread: &mut WireBytes<'_>) -> Result<CrossingKey, PackDecodeFault> {
        let column = ColumnNumber::from(self.wire.read_u32(unread)?.0);
        let raw = self.wire.read_bytes(unread)?.0;
        Ok(CrossingKey {
            column,
            text: KeyBytes::from(TextBytes::from(raw.as_slice())),
        })
    }

    /// Write [`NodeDemand`].
    fn enc_node_demand(&self, encoded: &mut WireOwnedBytes, demand: &NodeDemand) {
        match demand {
            NodeDemand::Column { step, column, keys } => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.operators.enc_step(encoded, *step);
                self.wire.write_u32(encoded, WireU32(u32::from(*column)));
                self.wire
                    .write_slice(encoded, keys, |buf, item| self.enc_crossing_key(buf, item));
            }
            NodeDemand::Children(inner, extent) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.enc_node_demand(encoded, inner);
                self.enc_extent(encoded, *extent);
            }
            NodeDemand::Below(inner, extent) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.enc_node_demand(encoded, inner);
                self.enc_extent(encoded, *extent);
            }
            NodeDemand::Above(inner, extent) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.enc_node_demand(encoded, inner);
                self.enc_extent(encoded, *extent);
            }
            NodeDemand::Union(items) => {
                self.wire.write_tag(encoded, WireTag(4_u8));
                self.wire
                    .write_slice(encoded, items, |buf, item| self.enc_node_demand(buf, item));
            }
        }
    }

    /// Read [`NodeDemand`] with bounded nesting depth.
    fn dec_node_demand(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<NodeDemand, PackDecodeFault> {
        let next = self.wire.descend_depth(depth)?;
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(NodeDemand::Column {
                step: self.operators.dec_step(unread)?,
                column: ColumnNumber::from(self.wire.read_u32(unread)?.0),
                keys: self
                    .wire
                    .read_vec(unread, |cur| self.dec_crossing_key(cur))?,
            }),
            1_u8 => Ok(NodeDemand::Children(
                Box::new(self.dec_node_demand(unread, next)?),
                self.dec_extent(unread)?,
            )),
            2_u8 => Ok(NodeDemand::Below(
                Box::new(self.dec_node_demand(unread, next)?),
                self.dec_extent(unread)?,
            )),
            3_u8 => Ok(NodeDemand::Above(
                Box::new(self.dec_node_demand(unread, next)?),
                self.dec_extent(unread)?,
            )),
            4_u8 => Ok(NodeDemand::Union(
                self.wire
                    .read_vec(unread, |cur| self.dec_node_demand(cur, next))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`Crossing`].
    fn enc_crossing(&self, encoded: &mut WireOwnedBytes, crossing: &Crossing) {
        self.operators.enc_step(encoded, crossing.step);
        self.wire
            .write_slice(encoded, &crossing.columns.0, |buf, &col| {
                self.wire.write_u32(buf, WireU32(u32::from(col)));
            });
        self.wire.write_slice(encoded, &crossing.keys, |buf, item| {
            self.enc_crossing_key(buf, item);
        });
        match &crossing.bound {
            CrossingBound::All => self.wire.write_tag(encoded, WireTag(0_u8)),
            CrossingBound::KeyedBy { column, nodes } => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*column)));
                self.enc_node_demand(encoded, nodes);
            }
            CrossingBound::Reachable(nodes) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.enc_node_demand(encoded, nodes);
            }
            CrossingBound::BelowAncestorDomain(step) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.operators.enc_step(encoded, *step);
            }
        }
        self.plans.enc_subject(encoded, crossing.subject);
        self.operators.enc_shape(encoded, &crossing.shape);
    }

    /// Read [`Crossing`].
    fn dec_crossing(&self, unread: &mut WireBytes<'_>) -> Result<Crossing, PackDecodeFault> {
        let step = self.operators.dec_step(unread)?;
        let columns = ColumnSet(
            self.wire
                .read_vec(unread, |cur| {
                    Ok(ColumnNumber::from(self.wire.read_u32(cur)?.0))
                })?
                .into_boxed_slice(),
        );
        let keys = self
            .wire
            .read_vec(unread, |cur| self.dec_crossing_key(cur))?;
        let bound = match self.wire.read_tag(unread)?.0 {
            0_u8 => CrossingBound::All,
            1_u8 => CrossingBound::KeyedBy {
                column: ColumnNumber::from(self.wire.read_u32(unread)?.0),
                nodes: self.dec_node_demand(unread, WireDepth(0_u8))?,
            },
            2_u8 => CrossingBound::Reachable(self.dec_node_demand(unread, WireDepth(0_u8))?),
            3_u8 => CrossingBound::BelowAncestorDomain(self.operators.dec_step(unread)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let subject = self.plans.dec_subject(unread)?;
        let shape = self.operators.dec_shape(unread)?;
        Ok(Crossing {
            step,
            columns,
            keys,
            bound,
            subject,
            shape,
        })
    }

    /// Write [`RuleCut`].
    fn enc_cut(&self, encoded: &mut WireOwnedBytes, cut: &RuleCut) {
        match cut {
            RuleCut::FileLocal => self.wire.write_tag(encoded, WireTag(0_u8)),
            RuleCut::ProjectOnly => self.wire.write_tag(encoded, WireTag(1_u8)),
            RuleCut::Split(inner) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire.write_slice(encoded, &inner.steps, |buf, &scope| {
                    self.plans.enc_scope(buf, scope);
                });
                self.wire
                    .write_slice(encoded, &inner.crossing, |buf, item| {
                        self.enc_crossing(buf, item);
                    });
                self.plans.enc_scope(encoded, inner.emit);
            }
        }
    }

    /// Read [`RuleCut`].
    fn dec_cut(&self, unread: &mut WireBytes<'_>) -> Result<RuleCut, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(RuleCut::FileLocal),
            1_u8 => Ok(RuleCut::ProjectOnly),
            2_u8 => Ok(RuleCut::Split(Cut {
                steps: self
                    .wire
                    .read_vec(unread, |cur| self.plans.dec_scope(cur))?,
                crossing: self.wire.read_vec(unread, |cur| self.dec_crossing(cur))?,
                emit: self.plans.dec_scope(unread)?,
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`RuleSlice`].
    fn enc_slice(
        &self,
        encoded: &mut WireOwnedBytes,
        slice: &RuleSlice,
    ) -> Result<(), PackFrameFault> {
        match slice {
            RuleSlice::Unsliced => self.wire.write_tag(encoded, WireTag(0_u8)),
            RuleSlice::Sliced(file) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire
                    .try_write_slice(encoded, &file.relations, |buf, &rel| {
                        self.operators.enc_relation(buf, rel)
                    })?;
                self.wire.write_slice(encoded, &file.steps, |buf, &scope| {
                    self.plans.enc_scope(buf, scope);
                });
            }
        }
        Ok(())
    }

    /// Read [`RuleSlice`].
    fn dec_slice(&self, unread: &mut WireBytes<'_>) -> Result<RuleSlice, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(RuleSlice::Unsliced),
            1_u8 => Ok(RuleSlice::Sliced(FileSlice {
                relations: self
                    .wire
                    .read_vec(unread, |cur| self.operators.dec_relation(cur))?,
                steps: self
                    .wire
                    .read_vec(unread, |cur| self.plans.dec_scope(cur))?,
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PlanEmit`].
    fn enc_plan_emit(&self, encoded: &mut WireOwnedBytes, emit: &PlanEmit) {
        self.operators.enc_step(encoded, emit.step);
        self.wire.write_str(encoded, WireStr(emit.subject.as_ref()));
        self.wire.write_slice(encoded, &emit.key, |buf, col| {
            self.wire.write_str(buf, WireStr(col.as_ref()));
        });
        self.wire
            .write_u32(encoded, WireU32(u32::from(emit.subject_column)));
    }

    /// Read [`PlanEmit`].
    fn dec_plan_emit(&self, unread: &mut WireBytes<'_>) -> Result<PlanEmit, PackDecodeFault> {
        Ok(PlanEmit {
            step: self.operators.dec_step(unread)?,
            subject: EmitSubject::from(self.wire.read_string(unread)?.0),
            key: self.wire.read_vec(unread, |cur| {
                Ok(ColumnName::from(self.wire.read_string(cur)?.0))
            })?,
            subject_column: ColumnNumber::from(self.wire.read_u32(unread)?.0),
        })
    }

    /// Write [`CompactCatalogSnapshot`].
    fn enc_catalog(
        &self,
        encoded: &mut WireOwnedBytes,
        catalog: &CompactCatalogSnapshot,
    ) -> Result<(), PackFrameFault> {
        self.wire
            .try_write_slice(encoded, &catalog.catalog_relations, |buf, rel| {
                self.wire.write_str(buf, WireStr(rel.name.as_ref()));
                match rel.source {
                    RelationSource::Catalog(cat) => {
                        self.wire.write_tag(buf, WireTag(0_u8));
                        self.operators.enc_relation(buf, cat)?;
                    }
                    RelationSource::Declared => self.wire.write_tag(buf, WireTag(1_u8)),
                    RelationSource::Hosted(host) => {
                        self.wire.write_tag(buf, WireTag(2_u8));
                        self.wire.write_u32(buf, WireU32(u32::from(host)));
                    }
                    RelationSource::Observation(obs) => {
                        self.wire.write_tag(buf, WireTag(3_u8));
                        self.wire.write_u32(buf, WireU32(u32::from(obs)));
                    }
                }
                self.operators.enc_shape(buf, &rel.shape);
                Ok::<(), PackFrameFault>(())
            })?;
        self.calls
            .enc_calls(encoded, CallPool::Catalog, &catalog.call_pool);
        self.wire
            .try_write_slice(encoded, &catalog.planned_rules, |buf, rule| {
                self.wire
                    .write_u32(buf, WireU32(u32::from(rule.rule_ordinal)));
                self.wire.write_slice(buf, &rule.pool_steps, |inner, idx| {
                    self.wire.write_u32(inner, WireU32(idx.0));
                });
                match &rule.rule_emit {
                    RuleEmit::Unwritten => self.wire.write_tag(buf, WireTag(0_u8)),
                    RuleEmit::Written(plan) => {
                        self.wire.write_tag(buf, WireTag(1_u8));
                        self.enc_plan_emit(buf, plan);
                    }
                }
                self.enc_cut(buf, &rule.rule_cut);
                self.enc_slice(buf, &rule.rule_slice)?;
                self.wire
                    .write_slice(buf, &rule.step_scopes, |inner, &scope| {
                        self.plans.enc_scope(inner, scope);
                    });
                Ok(())
            })
    }

    /// Read [`CompactCatalogSnapshot`].
    fn dec_catalog(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<CompactCatalogSnapshot, PackDecodeFault> {
        let catalog_relations = self.wire.read_vec(unread, |cur| {
            let name = RelationName::from(self.wire.read_string(cur)?.0);
            let source = match self.wire.read_tag(cur)?.0 {
                0_u8 => RelationSource::Catalog(self.operators.dec_relation(cur)?),
                1_u8 => RelationSource::Declared,
                2_u8 => RelationSource::Hosted(HostedNumber::from(self.wire.read_u32(cur)?.0)),
                3_u8 => RelationSource::Observation(ObservationBindingId::from(
                    self.wire.read_u32(cur)?.0,
                )),
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let shape = self.operators.dec_shape(cur)?;
            Ok(PlanRelation {
                name,
                source,
                shape,
            })
        })?;
        let call_pool = self.wire.read_vec(unread, |cur| self.calls.dec_call(cur))?;
        let planned_rules = self.wire.read_vec(unread, |cur| {
            let rule_ordinal = RuleOrdinal::from(self.wire.read_u32(cur)?.0);
            let pool_steps = self.wire.read_vec(cur, |inner| {
                Ok(SnapshotStepIndex(self.wire.read_u32(inner)?.0))
            })?;
            let rule_emit = match self.wire.read_tag(cur)?.0 {
                0_u8 => RuleEmit::Unwritten,
                1_u8 => RuleEmit::Written(self.dec_plan_emit(cur)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let rule_cut = self.dec_cut(cur)?;
            let rule_slice = self.dec_slice(cur)?;
            let step_scopes = self.wire.read_vec(cur, |cur| self.plans.dec_scope(cur))?;
            Ok(CompactPlannedRuleSnapshot {
                rule_ordinal,
                pool_steps,
                rule_emit,
                rule_cut,
                rule_slice,
                step_scopes,
            })
        })?;
        Ok(CompactCatalogSnapshot {
            catalog_relations,
            call_pool,
            planned_rules,
        })
    }

    /// Write a [`RuleIndexEntry`] slice.
    fn enc_rule_index(&self, encoded: &mut WireOwnedBytes, entries: &[RuleIndexEntry]) {
        self.wire.write_slice(encoded, entries, |buf, entry| {
            self.wire.write_u32(buf, WireU32(u32::from(entry.rule)));
            self.operators.enc_count(buf, entry.index);
        });
    }

    /// Read a [`RuleIndexEntry`] vector.
    fn dec_rule_index(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<Vec<RuleIndexEntry>, PackDecodeFault> {
        self.wire.read_vec(unread, |cur| {
            Ok(RuleIndexEntry {
                rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                index: self.operators.dec_count(cur)?,
            })
        })
    }

    /// Write [`AdmittedRecordSnapshot`].
    fn enc_admitted(&self, encoded: &mut WireOwnedBytes, rec: &AdmittedRecordSnapshot) {
        self.wire.write_u32(encoded, WireU32(rec.plan_id.0));
        self.wire
            .write_slice(encoded, &rec.rule_bases, |buf, base| {
                self.wire.write_str(buf, WireStr(base.name.as_ref()));
                self.wire.write_u32(buf, WireU32(u32::from(base.input)));
                self.wire.write_u32(buf, WireU32(u32::from(base.node)));
            });
        self.wire
            .write_slice(encoded, &rec.rule_hosted, |buf, &host| {
                self.wire.write_u32(buf, WireU32(u32::from(host)));
            });
        for tag in AdmissionTags::from(rec.rule_admission).0 {
            self.wire.write_tag(encoded, tag);
        }
        match &rec.remapped_cut {
            OptionalRuleCut::Absent => self.wire.write_tag(encoded, WireTag(0_u8)),
            OptionalRuleCut::Cut(cut) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.enc_cut(encoded, cut);
            }
        }
    }

    /// Read [`AdmittedRecordSnapshot`].
    fn dec_admitted(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<AdmittedRecordSnapshot, PackDecodeFault> {
        let plan_id = PlanPoolId(self.wire.read_u32(unread)?.0);
        let rule_bases = self.wire.read_vec(unread, |cur| {
            Ok(ProgramBase {
                name: RelationName::from(self.wire.read_string(cur)?.0),
                input: RelationInput::from(self.wire.read_u32(cur)?.0),
                node: PlanNodeId::from(self.wire.read_u32(cur)?.0),
            })
        })?;
        let rule_hosted = self.wire.read_vec(unread, |cur| {
            Ok(HostedNumber::from(self.wire.read_u32(cur)?.0))
        })?;
        let rule_admission = AdmissionTags([
            self.wire.read_tag(unread)?,
            self.wire.read_tag(unread)?,
            self.wire.read_tag(unread)?,
            self.wire.read_tag(unread)?,
        ])
        .decode()?;
        let remapped_cut = match self.wire.read_tag(unread)?.0 {
            0_u8 => OptionalRuleCut::Absent,
            1_u8 => OptionalRuleCut::Cut(self.dec_cut(unread)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(AdmittedRecordSnapshot {
            plan_id,
            rule_bases,
            rule_hosted,
            rule_admission,
            remapped_cut,
        })
    }

    /// Write [`RuleCoverage`].
    fn enc_coverage(&self, encoded: &mut WireOwnedBytes, cov: &RuleCoverage) {
        self.plans.enc_scope(encoded, cov.emit);
        self.wire
            .write_slice(encoded, &cov.frontiers, |buf, &step| {
                self.operators.enc_step(buf, step);
            });
        self.wire.write_slice(encoded, &cov.reads, |buf, name| {
            self.wire.write_str(buf, WireStr(name.as_ref()));
        });
        self.wire
            .write_slice(encoded, &cov.negative_file, |buf, name| {
                self.wire.write_str(buf, WireStr(name.as_ref()));
            });
        self.wire
            .write_slice(encoded, &cov.negative_project, |buf, name| {
                self.wire.write_str(buf, WireStr(name.as_ref()));
            });
    }

    /// Read [`RuleCoverage`].
    fn dec_coverage(&self, unread: &mut WireBytes<'_>) -> Result<RuleCoverage, PackDecodeFault> {
        Ok(RuleCoverage {
            emit: self.plans.dec_scope(unread)?,
            frontiers: self
                .wire
                .read_vec(unread, |cur| self.operators.dec_step(cur))?
                .into_boxed_slice(),
            reads: self
                .wire
                .read_vec(unread, |cur| {
                    Ok(RelationName::from(self.wire.read_string(cur)?.0))
                })?
                .into_boxed_slice(),
            negative_file: self
                .wire
                .read_vec(unread, |cur| {
                    Ok(RelationName::from(self.wire.read_string(cur)?.0))
                })?
                .into_boxed_slice(),
            negative_project: self
                .wire
                .read_vec(unread, |cur| {
                    Ok(RelationName::from(self.wire.read_string(cur)?.0))
                })?
                .into_boxed_slice(),
        })
    }
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    L: CallCodec<Instruments = I>,
    D: PreparedCodec<Instruments = I>,
    X: SnapshotPrograms<Instruments = I> + Send + Sync,
    I: instrumentation::Instruments,
> ProgramCodec for ProgramCodecService<W, O, L, D, X, I>
{
    type Instruments = I;
    const PAYLOAD_VERSION: [u8; super::super::super::constants::VERSION_BYTES] =
        super::super::super::constants::V1_PAYLOAD;

    fn encode_programs_payload(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<WireOwnedBytes, PackFrameFault> {
        // Snapshot extraction owns its own outcome. Only count wire encoding
        // after a persistable snapshot exists, including any ordinal failures.
        let snap = self
            .snapshots
            .snapshot_programs(programs)
            .map_err(|_err| PackFrameFault::SnapshotRefused)?;
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::encode_programs_payload)).into(),
            || {
                let mut encoded = self
                    .wire
                    .writer_with_bytes(WireBytes(&snap.symbols.bytes.0));
                self.wire
                    .write_slice(&mut encoded, &snap.symbols.ends, |buf, end| {
                        self.wire.write_u32(buf, WireU32(end.0));
                    });
                self.wire
                    .write_slice(&mut encoded, &snap.symbols.reserved, |buf, &id| {
                        self.wire.write_u32(buf, WireU32(u32::from(id)));
                    });
                self.wire
                    .write_u32(&mut encoded, WireU32(u32::from(snap.absent)));
                self.wire.write_len(&mut encoded, WireLen(snap.plans.len()));
                for plan in &snap.plans {
                    self.plans.enc_prepared(&mut encoded, plan)?;
                }
                self.wire
                    .write_len(&mut encoded, WireLen(snap.catalogs.len()));
                for catalog in &snap.catalogs {
                    self.enc_catalog(&mut encoded, catalog)?;
                }
                self.enc_rule_index(&mut encoded, &snap.admitted_index);
                self.wire
                    .write_slice(&mut encoded, &snap.admitted, |buf, item| {
                        self.enc_admitted(buf, item);
                    });
                self.enc_rule_index(&mut encoded, &snap.emit_index);
                self.wire
                    .write_slice(&mut encoded, &snap.emits, |buf, item| {
                        self.enc_plan_emit(buf, item);
                    });
                self.enc_rule_index(&mut encoded, &snap.ordinary_coverage);
                self.enc_rule_index(&mut encoded, &snap.slice_coverage);
                self.wire
                    .write_slice(&mut encoded, &snap.coverages, |buf, item| {
                        self.enc_coverage(buf, item);
                    });
                self.wire
                    .write_slice(&mut encoded, &snap.plan_index, |buf, loc| {
                        self.wire
                            .write_u32(buf, WireU32(u32::from(loc.rule_ordinal)));
                        self.operators.enc_count(buf, loc.catalog_index);
                        self.operators.enc_count(buf, loc.planned_index);
                    });
                match &snap.shared_build {
                    OptionalSharedPlan::Absent => self.wire.write_tag(&mut encoded, WireTag(0_u8)),
                    OptionalSharedPlan::Shared(shared) => {
                        self.wire.write_tag(&mut encoded, WireTag(1_u8));
                        self.wire
                            .write_u32(&mut encoded, WireU32(shared.shared_plan_id.0));
                        self.wire
                            .write_slice(&mut encoded, &shared.binding_nodes, |buf, entry| {
                                self.operators.enc_count(buf, entry.binding.0);
                                self.wire.write_slice(buf, &entry.node_ids, |inner, &id| {
                                    self.wire.write_u32(inner, WireU32(u32::from(id)));
                                });
                            });
                        self.wire.write_slice(
                            &mut encoded,
                            &shared.loaded_bindings,
                            |buf, entry| {
                                self.wire
                                    .write_u32(buf, WireU32(u32::from(entry.rule_ordinal)));
                                self.operators.enc_count(buf, entry.binding_number.0);
                                self.wire
                                    .write_u32(buf, WireU32(u32::from(entry.dense_ordinal)));
                            },
                        );
                    }
                }
                Ok(encoded)
            },
        )
    }

    fn decode_programs_payload(
        &self,
        raw: WireBytes<'_>,
    ) -> Result<ProgramsSnapshot, PackDecodeFault> {
        let mut unread = raw;
        let symbols = DictionarySnapshot {
            bytes: DictionaryBytes(self.wire.read_bytes(&mut unread)?.0),
            ends: self.wire.read_vec(&mut unread, |cur| {
                Ok(SlotEndOffset(self.wire.read_u32(cur)?.0))
            })?,
            reserved: self.wire.read_vec(&mut unread, |cur| {
                Ok(TextId::from(self.wire.read_u32(cur)?.0))
            })?,
        };
        let absent = TextId::from(self.wire.read_u32(&mut unread)?.0);
        let plans = self
            .wire
            .read_vec(&mut unread, |cur| self.plans.dec_prepared(cur))?;
        let catalogs = self
            .wire
            .read_vec(&mut unread, |cur| self.dec_catalog(cur))?;
        let admitted_index = self.dec_rule_index(&mut unread)?;
        let admitted = self
            .wire
            .read_vec(&mut unread, |cur| self.dec_admitted(cur))?;
        let emit_index = self.dec_rule_index(&mut unread)?;
        let emits = self
            .wire
            .read_vec(&mut unread, |cur| self.dec_plan_emit(cur))?;
        let ordinary_coverage = self.dec_rule_index(&mut unread)?;
        let slice_coverage = self.dec_rule_index(&mut unread)?;
        let coverages = self
            .wire
            .read_vec(&mut unread, |cur| self.dec_coverage(cur))?;
        let plan_index = self.wire.read_vec(&mut unread, |cur| {
            Ok(PlanLocationSnapshot {
                rule_ordinal: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                catalog_index: self.operators.dec_count(cur)?,
                planned_index: self.operators.dec_count(cur)?,
            })
        })?;
        let shared_build = match self.wire.read_tag(&mut unread)?.0 {
            0_u8 => OptionalSharedPlan::Absent,
            1_u8 => OptionalSharedPlan::Shared(SharedLoadedPlanSnapshot {
                shared_plan_id: PlanPoolId(self.wire.read_u32(&mut unread)?.0),
                binding_nodes: self.wire.read_vec(&mut unread, |cur| {
                    Ok(BindingNodesEntry {
                        binding: BindingNumber(self.operators.dec_count(cur)?),
                        node_ids: self.wire.read_vec(cur, |inner| {
                            Ok(PlanNodeId::from(self.wire.read_u32(inner)?.0))
                        })?,
                    })
                })?,
                loaded_bindings: self.wire.read_vec(&mut unread, |cur| {
                    Ok(LoadedRuleBindingSnapshot {
                        rule_ordinal: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                        binding_number: BindingNumber(self.operators.dec_count(cur)?),
                        dense_ordinal: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                    })
                })?,
            }),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        self.wire.check_exhausted(unread)?;
        Ok(ProgramsSnapshot {
            symbols,
            absent,
            plans,
            catalogs,
            admitted_index,
            admitted,
            emit_index,
            emits,
            ordinary_coverage,
            slice_coverage,
            coverages,
            plan_index,
            shared_build,
        })
    }
}
