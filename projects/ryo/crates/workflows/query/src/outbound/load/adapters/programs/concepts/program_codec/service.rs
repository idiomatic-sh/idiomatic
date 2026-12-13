//! Direct binary wire encoding and decoding for [`ProgramsSnapshot`].

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireLen, WireOwnedBytes, WireReader, WireStr, WireTag, WireU32,
    WireWriter,
};
use ryo_operators::{
    ColumnSet, HostedNumber, ObservationBindingId, PlanNodeId, RelationInput, RuleOrdinal,
};
use ryo_plan::partition::service::bytes as key_bytes;
use ryo_plan::{
    BindingNumber, Crossing, CrossingBound, CrossingKey, Cut, EmitSubject, FileSlice, KeyBytes,
    NodeDemand, PlanEmit, PlanRelation, RelationSource, RuleCut, RuleEmit, RuleSlice,
};
use ryo_programs::{
    Admission, AdmittedRecordSnapshot, BindingNodesEntry, CompactCatalogSnapshot,
    CompactPlannedRuleSnapshot, HostFiles, HostSlicing, InventoryNeed, LayoutUse,
    LoadedRuleBindingSnapshot, OptionalRuleCut, OptionalSharedPlan, PlanLocationSnapshot,
    PlanPoolId, ProgramBase, ProgramsSnapshot, RuleCoverage, RuleIndexEntry,
    SharedLoadedPlanSnapshot, SnapshotStepIndex,
};
use ryo_relations::{NodeExtent, RelationName};
use ryo_symbols::intern::types::{DictionaryBytes, DictionarySnapshot, SlotEndOffset};
use ryo_symbols::{TextBytes, TextId};
use ryo_table::{ColumnName, ColumnNumber};

use super::super::super::adapter::SnapshotPrograms;
use super::super::call_codec::service::CallCodec;
use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;
use super::super::prepared_codec::service::PreparedCodec;

/// Binary wire codec for [`ryo_programs::ProgramsSnapshot`].
pub(in crate::outbound::load) trait ProgramCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Encode a refusal-free group and release the snapshot before framing.
    fn encode_programs_payload(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<WireOwnedBytes, ryo_programs::ProgramsSnapshotFault>;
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
    X: SnapshotPrograms<Instruments = I>,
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
    fn enc_extent(&self, writer: &mut WireWriter, extent: NodeExtent) {
        let tag = match extent {
            NodeExtent::Embedded => 0_u8,
            NodeExtent::Own => 1_u8,
        };
        self.wire.write_tag(writer, WireTag(tag));
    }

    /// Read [`NodeExtent`].
    fn dec_extent(&self, reader: &mut WireReader<'_>) -> Result<NodeExtent, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(NodeExtent::Embedded),
            1_u8 => Ok(NodeExtent::Own),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`CrossingKey`].
    fn enc_crossing_key(&self, writer: &mut WireWriter, key: &CrossingKey) {
        self.wire.write_u32(writer, WireU32(u32::from(key.column)));
        let raw: &[u8] = key_bytes(&key.text).into();
        self.wire.write_bytes(writer, WireBytes(raw));
    }

    /// Read [`CrossingKey`].
    fn dec_crossing_key(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<CrossingKey, PackDecodeFault> {
        let column = ColumnNumber::from(self.wire.read_u32(reader)?.0);
        let raw = self.wire.read_bytes(reader)?.0;
        Ok(CrossingKey {
            column,
            text: KeyBytes::from(TextBytes::from(raw.as_slice())),
        })
    }

    /// Write [`NodeDemand`].
    fn enc_node_demand(&self, writer: &mut WireWriter, demand: &NodeDemand) {
        match demand {
            NodeDemand::Column { step, column, keys } => {
                self.wire.write_tag(writer, WireTag(0_u8));
                self.operators.enc_step(writer, *step);
                self.wire.write_u32(writer, WireU32(u32::from(*column)));
                self.wire
                    .write_slice(writer, keys, |buf, item| self.enc_crossing_key(buf, item));
            }
            NodeDemand::Children(inner, extent) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.enc_node_demand(writer, inner);
                self.enc_extent(writer, *extent);
            }
            NodeDemand::Below(inner, extent) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.enc_node_demand(writer, inner);
                self.enc_extent(writer, *extent);
            }
            NodeDemand::Above(inner, extent) => {
                self.wire.write_tag(writer, WireTag(3_u8));
                self.enc_node_demand(writer, inner);
                self.enc_extent(writer, *extent);
            }
            NodeDemand::Union(items) => {
                self.wire.write_tag(writer, WireTag(4_u8));
                self.wire
                    .write_slice(writer, items, |buf, item| self.enc_node_demand(buf, item));
            }
        }
    }

    /// Read [`NodeDemand`] with bounded nesting depth.
    fn dec_node_demand(
        &self,
        reader: &mut WireReader<'_>,
        depth: WireDepth,
    ) -> Result<NodeDemand, PackDecodeFault> {
        let next = self.wire.descend_depth(depth)?;
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(NodeDemand::Column {
                step: self.operators.dec_step(reader)?,
                column: ColumnNumber::from(self.wire.read_u32(reader)?.0),
                keys: self
                    .wire
                    .read_vec(reader, |cur| self.dec_crossing_key(cur))?,
            }),
            1_u8 => Ok(NodeDemand::Children(
                Box::new(self.dec_node_demand(reader, next)?),
                self.dec_extent(reader)?,
            )),
            2_u8 => Ok(NodeDemand::Below(
                Box::new(self.dec_node_demand(reader, next)?),
                self.dec_extent(reader)?,
            )),
            3_u8 => Ok(NodeDemand::Above(
                Box::new(self.dec_node_demand(reader, next)?),
                self.dec_extent(reader)?,
            )),
            4_u8 => Ok(NodeDemand::Union(
                self.wire
                    .read_vec(reader, |cur| self.dec_node_demand(cur, next))?,
            )),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`Crossing`].
    fn enc_crossing(&self, writer: &mut WireWriter, crossing: &Crossing) {
        self.operators.enc_step(writer, crossing.step);
        self.wire
            .write_slice(writer, &crossing.columns.0, |buf, &col| {
                self.wire.write_u32(buf, WireU32(u32::from(col)));
            });
        self.wire.write_slice(writer, &crossing.keys, |buf, item| {
            self.enc_crossing_key(buf, item);
        });
        match &crossing.bound {
            CrossingBound::All => self.wire.write_tag(writer, WireTag(0_u8)),
            CrossingBound::KeyedBy { column, nodes } => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*column)));
                self.enc_node_demand(writer, nodes);
            }
            CrossingBound::Reachable(nodes) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.enc_node_demand(writer, nodes);
            }
            CrossingBound::BelowAncestorDomain(step) => {
                self.wire.write_tag(writer, WireTag(3_u8));
                self.operators.enc_step(writer, *step);
            }
        }
        self.plans.enc_subject(writer, crossing.subject);
        self.operators.enc_shape(writer, &crossing.shape);
    }

    /// Read [`Crossing`].
    fn dec_crossing(&self, reader: &mut WireReader<'_>) -> Result<Crossing, PackDecodeFault> {
        let step = self.operators.dec_step(reader)?;
        let columns = ColumnSet(
            self.wire
                .read_vec(reader, |cur| {
                    Ok(ColumnNumber::from(self.wire.read_u32(cur)?.0))
                })?
                .into_boxed_slice(),
        );
        let keys = self
            .wire
            .read_vec(reader, |cur| self.dec_crossing_key(cur))?;
        let bound = match self.wire.read_tag(reader)?.0 {
            0_u8 => CrossingBound::All,
            1_u8 => CrossingBound::KeyedBy {
                column: ColumnNumber::from(self.wire.read_u32(reader)?.0),
                nodes: self.dec_node_demand(reader, WireDepth(0_u8))?,
            },
            2_u8 => CrossingBound::Reachable(self.dec_node_demand(reader, WireDepth(0_u8))?),
            3_u8 => CrossingBound::BelowAncestorDomain(self.operators.dec_step(reader)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let subject = self.plans.dec_subject(reader)?;
        let shape = self.operators.dec_shape(reader)?;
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
    fn enc_cut(&self, writer: &mut WireWriter, cut: &RuleCut) {
        match cut {
            RuleCut::FileLocal => self.wire.write_tag(writer, WireTag(0_u8)),
            RuleCut::ProjectOnly => self.wire.write_tag(writer, WireTag(1_u8)),
            RuleCut::Split(inner) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.wire.write_slice(writer, &inner.steps, |buf, &scope| {
                    self.plans.enc_scope(buf, scope);
                });
                self.wire.write_slice(writer, &inner.crossing, |buf, item| {
                    self.enc_crossing(buf, item);
                });
                self.plans.enc_scope(writer, inner.emit);
            }
        }
    }

    /// Read [`RuleCut`].
    fn dec_cut(&self, reader: &mut WireReader<'_>) -> Result<RuleCut, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(RuleCut::FileLocal),
            1_u8 => Ok(RuleCut::ProjectOnly),
            2_u8 => Ok(RuleCut::Split(Cut {
                steps: self
                    .wire
                    .read_vec(reader, |cur| self.plans.dec_scope(cur))?,
                crossing: self.wire.read_vec(reader, |cur| self.dec_crossing(cur))?,
                emit: self.plans.dec_scope(reader)?,
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`RuleSlice`].
    fn enc_slice(&self, writer: &mut WireWriter, slice: &RuleSlice) {
        match slice {
            RuleSlice::Unsliced => self.wire.write_tag(writer, WireTag(0_u8)),
            RuleSlice::Sliced(file) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_slice(writer, &file.relations, |buf, &rel| {
                    self.operators.enc_relation(buf, rel);
                });
                self.wire.write_slice(writer, &file.steps, |buf, &scope| {
                    self.plans.enc_scope(buf, scope);
                });
            }
        }
    }

    /// Read [`RuleSlice`].
    fn dec_slice(&self, reader: &mut WireReader<'_>) -> Result<RuleSlice, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(RuleSlice::Unsliced),
            1_u8 => Ok(RuleSlice::Sliced(FileSlice {
                relations: self
                    .wire
                    .read_vec(reader, |cur| self.operators.dec_relation(cur))?,
                steps: self
                    .wire
                    .read_vec(reader, |cur| self.plans.dec_scope(cur))?,
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PlanEmit`].
    fn enc_plan_emit(&self, writer: &mut WireWriter, emit: &PlanEmit) {
        self.operators.enc_step(writer, emit.step);
        self.wire.write_str(writer, WireStr(emit.subject.as_ref()));
        self.wire.write_slice(writer, &emit.key, |buf, col| {
            self.wire.write_str(buf, WireStr(col.as_ref()));
        });
        self.wire
            .write_u32(writer, WireU32(u32::from(emit.subject_column)));
    }

    /// Read [`PlanEmit`].
    fn dec_plan_emit(&self, reader: &mut WireReader<'_>) -> Result<PlanEmit, PackDecodeFault> {
        Ok(PlanEmit {
            step: self.operators.dec_step(reader)?,
            subject: EmitSubject::from(self.wire.read_string(reader)?.0),
            key: self.wire.read_vec(reader, |cur| {
                Ok(ColumnName::from(self.wire.read_string(cur)?.0))
            })?,
            subject_column: ColumnNumber::from(self.wire.read_u32(reader)?.0),
        })
    }

    /// Write [`CompactCatalogSnapshot`].
    fn enc_catalog(&self, writer: &mut WireWriter, catalog: &CompactCatalogSnapshot) {
        self.wire
            .write_slice(writer, &catalog.catalog_relations, |buf, rel| {
                self.wire.write_str(buf, WireStr(rel.name.as_ref()));
                match rel.source {
                    RelationSource::Catalog(cat) => {
                        self.wire.write_tag(buf, WireTag(0_u8));
                        self.operators.enc_relation(buf, cat);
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
            });
        self.calls
            .enc_calls(writer, CallPool::Catalog, &catalog.call_pool);
        self.wire
            .write_slice(writer, &catalog.planned_rules, |buf, rule| {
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
                self.enc_slice(buf, &rule.rule_slice);
                self.wire
                    .write_slice(buf, &rule.step_scopes, |inner, &scope| {
                        self.plans.enc_scope(inner, scope);
                    });
            });
    }

    /// Read [`CompactCatalogSnapshot`].
    fn dec_catalog(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<CompactCatalogSnapshot, PackDecodeFault> {
        let catalog_relations = self.wire.read_vec(reader, |cur| {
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
        let call_pool = self.wire.read_vec(reader, |cur| self.calls.dec_call(cur))?;
        let planned_rules = self.wire.read_vec(reader, |cur| {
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

    /// Write [`Admission`].
    fn enc_admission(&self, writer: &mut WireWriter, admission: Admission) {
        let files_tag = match admission.file_cells {
            HostFiles::Keyed => 0_u8,
            HostFiles::Unkeyed => 1_u8,
        };
        let slice_tag = match admission.sliced_host {
            HostSlicing::Sliced => 0_u8,
            HostSlicing::Unsliced => 1_u8,
        };
        let inv_tag = match admission.file_inventory {
            InventoryNeed::Needed => 0_u8,
            InventoryNeed::Unneeded => 1_u8,
        };
        let layout_tag = match admission.layout {
            LayoutUse::Proved => 0_u8,
            LayoutUse::Unproved => 1_u8,
        };
        self.wire.write_tag(writer, WireTag(files_tag));
        self.wire.write_tag(writer, WireTag(slice_tag));
        self.wire.write_tag(writer, WireTag(inv_tag));
        self.wire.write_tag(writer, WireTag(layout_tag));
    }

    /// Read [`Admission`].
    fn dec_admission(&self, reader: &mut WireReader<'_>) -> Result<Admission, PackDecodeFault> {
        let file_cells = match self.wire.read_tag(reader)?.0 {
            0_u8 => HostFiles::Keyed,
            1_u8 => HostFiles::Unkeyed,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let sliced_host = match self.wire.read_tag(reader)?.0 {
            0_u8 => HostSlicing::Sliced,
            1_u8 => HostSlicing::Unsliced,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let file_inventory = match self.wire.read_tag(reader)?.0 {
            0_u8 => InventoryNeed::Needed,
            1_u8 => InventoryNeed::Unneeded,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let layout = match self.wire.read_tag(reader)?.0 {
            0_u8 => LayoutUse::Proved,
            1_u8 => LayoutUse::Unproved,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(Admission {
            file_cells,
            sliced_host,
            file_inventory,
            layout,
        })
    }

    /// Write a [`RuleIndexEntry`] slice.
    fn enc_rule_index(&self, writer: &mut WireWriter, entries: &[RuleIndexEntry]) {
        self.wire.write_slice(writer, entries, |buf, entry| {
            self.wire.write_u32(buf, WireU32(u32::from(entry.rule)));
            self.operators.enc_count(buf, entry.index);
        });
    }

    /// Read a [`RuleIndexEntry`] vector.
    fn dec_rule_index(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<Vec<RuleIndexEntry>, PackDecodeFault> {
        self.wire.read_vec(reader, |cur| {
            Ok(RuleIndexEntry {
                rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                index: self.operators.dec_count(cur)?,
            })
        })
    }

    /// Write [`AdmittedRecordSnapshot`].
    fn enc_admitted(&self, writer: &mut WireWriter, rec: &AdmittedRecordSnapshot) {
        self.wire.write_u32(writer, WireU32(rec.plan_id.0));
        self.wire.write_slice(writer, &rec.rule_bases, |buf, base| {
            self.wire.write_str(buf, WireStr(base.name.as_ref()));
            self.wire.write_u32(buf, WireU32(u32::from(base.input)));
            self.wire.write_u32(buf, WireU32(u32::from(base.node)));
        });
        self.wire
            .write_slice(writer, &rec.rule_hosted, |buf, &host| {
                self.wire.write_u32(buf, WireU32(u32::from(host)));
            });
        self.enc_admission(writer, rec.rule_admission);
        match &rec.remapped_cut {
            OptionalRuleCut::Absent => self.wire.write_tag(writer, WireTag(0_u8)),
            OptionalRuleCut::Cut(cut) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.enc_cut(writer, cut);
            }
        }
    }

    /// Read [`AdmittedRecordSnapshot`].
    fn dec_admitted(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<AdmittedRecordSnapshot, PackDecodeFault> {
        let plan_id = PlanPoolId(self.wire.read_u32(reader)?.0);
        let rule_bases = self.wire.read_vec(reader, |cur| {
            Ok(ProgramBase {
                name: RelationName::from(self.wire.read_string(cur)?.0),
                input: RelationInput::from(self.wire.read_u32(cur)?.0),
                node: PlanNodeId::from(self.wire.read_u32(cur)?.0),
            })
        })?;
        let rule_hosted = self.wire.read_vec(reader, |cur| {
            Ok(HostedNumber::from(self.wire.read_u32(cur)?.0))
        })?;
        let rule_admission = self.dec_admission(reader)?;
        let remapped_cut = match self.wire.read_tag(reader)?.0 {
            0_u8 => OptionalRuleCut::Absent,
            1_u8 => OptionalRuleCut::Cut(self.dec_cut(reader)?),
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
    fn enc_coverage(&self, writer: &mut WireWriter, cov: &RuleCoverage) {
        self.plans.enc_scope(writer, cov.emit);
        self.wire.write_slice(writer, &cov.frontiers, |buf, &step| {
            self.operators.enc_step(buf, step);
        });
        self.wire.write_slice(writer, &cov.reads, |buf, name| {
            self.wire.write_str(buf, WireStr(name.as_ref()));
        });
        self.wire
            .write_slice(writer, &cov.negative_file, |buf, name| {
                self.wire.write_str(buf, WireStr(name.as_ref()));
            });
        self.wire
            .write_slice(writer, &cov.negative_project, |buf, name| {
                self.wire.write_str(buf, WireStr(name.as_ref()));
            });
    }

    /// Read [`RuleCoverage`].
    fn dec_coverage(&self, reader: &mut WireReader<'_>) -> Result<RuleCoverage, PackDecodeFault> {
        Ok(RuleCoverage {
            emit: self.plans.dec_scope(reader)?,
            frontiers: self
                .wire
                .read_vec(reader, |cur| self.operators.dec_step(cur))?
                .into_boxed_slice(),
            reads: self
                .wire
                .read_vec(reader, |cur| {
                    Ok(RelationName::from(self.wire.read_string(cur)?.0))
                })?
                .into_boxed_slice(),
            negative_file: self
                .wire
                .read_vec(reader, |cur| {
                    Ok(RelationName::from(self.wire.read_string(cur)?.0))
                })?
                .into_boxed_slice(),
            negative_project: self
                .wire
                .read_vec(reader, |cur| {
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
    X: SnapshotPrograms<Instruments = I>,
    I: instrumentation::Instruments,
> ProgramCodec for ProgramCodecService<W, O, L, D, X, I>
{
    type Instruments = I;

    fn encode_programs_payload(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<WireOwnedBytes, ryo_programs::ProgramsSnapshotFault> {
        let snap = self.snapshots.snapshot_programs(programs)?;
        Ok(self.instruments.measure(
            concat!(module_path!(), stringify!(::encode_programs_payload)).into(),
            || {
                let mut writer = self
                    .wire
                    .writer_with_bytes(WireBytes(&snap.symbols.bytes.0));
                self.wire
                    .write_slice(&mut writer, &snap.symbols.ends, |buf, end| {
                        self.wire.write_u32(buf, WireU32(end.0));
                    });
                self.wire
                    .write_slice(&mut writer, &snap.symbols.reserved, |buf, &id| {
                        self.wire.write_u32(buf, WireU32(u32::from(id)));
                    });
                self.wire
                    .write_u32(&mut writer, WireU32(u32::from(snap.absent)));
                self.wire.write_len(&mut writer, WireLen(snap.plans.len()));
                for plan in &snap.plans {
                    self.plans.enc_prepared(&mut writer, plan);
                }
                self.wire
                    .write_len(&mut writer, WireLen(snap.catalogs.len()));
                for catalog in &snap.catalogs {
                    self.enc_catalog(&mut writer, catalog);
                }
                self.enc_rule_index(&mut writer, &snap.admitted_index);
                self.wire
                    .write_slice(&mut writer, &snap.admitted, |buf, item| {
                        self.enc_admitted(buf, item);
                    });
                self.enc_rule_index(&mut writer, &snap.emit_index);
                self.wire
                    .write_slice(&mut writer, &snap.emits, |buf, item| {
                        self.enc_plan_emit(buf, item);
                    });
                self.enc_rule_index(&mut writer, &snap.ordinary_coverage);
                self.enc_rule_index(&mut writer, &snap.slice_coverage);
                self.wire
                    .write_slice(&mut writer, &snap.coverages, |buf, item| {
                        self.enc_coverage(buf, item);
                    });
                self.wire
                    .write_slice(&mut writer, &snap.plan_index, |buf, loc| {
                        self.wire
                            .write_u32(buf, WireU32(u32::from(loc.rule_ordinal)));
                        self.operators.enc_count(buf, loc.catalog_index);
                        self.operators.enc_count(buf, loc.planned_index);
                    });
                match &snap.shared_build {
                    OptionalSharedPlan::Absent => self.wire.write_tag(&mut writer, WireTag(0_u8)),
                    OptionalSharedPlan::Shared(shared) => {
                        self.wire.write_tag(&mut writer, WireTag(1_u8));
                        self.wire
                            .write_u32(&mut writer, WireU32(shared.shared_plan_id.0));
                        self.wire
                            .write_slice(&mut writer, &shared.binding_nodes, |buf, entry| {
                                self.operators.enc_count(buf, entry.binding.0);
                                self.wire.write_slice(buf, &entry.node_ids, |inner, &id| {
                                    self.wire.write_u32(inner, WireU32(u32::from(id)));
                                });
                            });
                        self.wire.write_slice(
                            &mut writer,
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
                writer.bytes
            },
        ))
    }

    fn decode_programs_payload(
        &self,
        raw: WireBytes<'_>,
    ) -> Result<ProgramsSnapshot, PackDecodeFault> {
        let mut reader = self.wire.reader_new(raw);
        let symbols = DictionarySnapshot {
            bytes: DictionaryBytes(self.wire.read_bytes(&mut reader)?.0),
            ends: self.wire.read_vec(&mut reader, |cur| {
                Ok(SlotEndOffset(self.wire.read_u32(cur)?.0))
            })?,
            reserved: self.wire.read_vec(&mut reader, |cur| {
                Ok(TextId::from(self.wire.read_u32(cur)?.0))
            })?,
        };
        let absent = TextId::from(self.wire.read_u32(&mut reader)?.0);
        let plans = self
            .wire
            .read_vec(&mut reader, |cur| self.plans.dec_prepared(cur))?;
        let catalogs = self
            .wire
            .read_vec(&mut reader, |cur| self.dec_catalog(cur))?;
        let admitted_index = self.dec_rule_index(&mut reader)?;
        let admitted = self
            .wire
            .read_vec(&mut reader, |cur| self.dec_admitted(cur))?;
        let emit_index = self.dec_rule_index(&mut reader)?;
        let emits = self
            .wire
            .read_vec(&mut reader, |cur| self.dec_plan_emit(cur))?;
        let ordinary_coverage = self.dec_rule_index(&mut reader)?;
        let slice_coverage = self.dec_rule_index(&mut reader)?;
        let coverages = self
            .wire
            .read_vec(&mut reader, |cur| self.dec_coverage(cur))?;
        let plan_index = self.wire.read_vec(&mut reader, |cur| {
            Ok(PlanLocationSnapshot {
                rule_ordinal: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                catalog_index: self.operators.dec_count(cur)?,
                planned_index: self.operators.dec_count(cur)?,
            })
        })?;
        let shared_build = match self.wire.read_tag(&mut reader)?.0 {
            0_u8 => OptionalSharedPlan::Absent,
            1_u8 => OptionalSharedPlan::Shared(SharedLoadedPlanSnapshot {
                shared_plan_id: PlanPoolId(self.wire.read_u32(&mut reader)?.0),
                binding_nodes: self.wire.read_vec(&mut reader, |cur| {
                    Ok(BindingNodesEntry {
                        binding: BindingNumber(self.operators.dec_count(cur)?),
                        node_ids: self.wire.read_vec(cur, |inner| {
                            Ok(PlanNodeId::from(self.wire.read_u32(inner)?.0))
                        })?,
                    })
                })?,
                loaded_bindings: self.wire.read_vec(&mut reader, |cur| {
                    Ok(LoadedRuleBindingSnapshot {
                        rule_ordinal: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                        binding_number: BindingNumber(self.operators.dec_count(cur)?),
                        dense_ordinal: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                    })
                })?,
            }),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        self.wire.finish_reader(&reader)?;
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
