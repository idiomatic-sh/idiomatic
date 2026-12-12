//! Direct binary wire encoding and decoding for [`ProgramsSnapshot`].

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
use super::super::call_codec::service::{CallEncoder, dec_call};
use super::super::operator_codec::service::{
    dec_count, dec_relation, dec_shape, dec_step, enc_count, enc_relation, enc_shape, enc_step,
};
use super::super::pack_wire::service::PayloadWriter;
use super::super::pack_wire::service::{
    descend_depth, finish_reader, read_bytes, read_string, read_tag, read_u32, read_vec,
    reader_new, write_bytes, write_len, write_slice, write_str, write_tag, write_u32,
};
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireLen, WireOwnedBytes, WireReader, WireStr, WireTag, WireU32,
    WireWriter,
};
use super::super::prepared_codec::service::PreparedEncoder;
use super::super::prepared_codec::service::{
    dec_prepared, dec_scope, dec_subject, enc_scope, enc_subject,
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

/// Write [`NodeExtent`].
fn enc_extent(writer: &mut WireWriter, extent: NodeExtent) {
    let tag = match extent {
        NodeExtent::Embedded => 0_u8,
        NodeExtent::Own => 1_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read [`NodeExtent`].
fn dec_extent(reader: &mut WireReader<'_>) -> Result<NodeExtent, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(NodeExtent::Embedded),
        1_u8 => Ok(NodeExtent::Own),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`CrossingKey`].
fn enc_crossing_key(writer: &mut WireWriter, key: &CrossingKey) {
    write_u32(writer, WireU32(u32::from(key.column)));
    let raw: &[u8] = key_bytes(&key.text).into();
    write_bytes(writer, WireBytes(raw));
}

/// Read [`CrossingKey`].
fn dec_crossing_key(reader: &mut WireReader<'_>) -> Result<CrossingKey, PackDecodeFault> {
    let column = ColumnNumber::from(read_u32(reader)?.0);
    let raw = read_bytes(reader)?.0;
    Ok(CrossingKey {
        column,
        text: KeyBytes::from(TextBytes::from(raw.as_slice())),
    })
}

/// Write [`NodeDemand`].
fn enc_node_demand(writer: &mut WireWriter, demand: &NodeDemand) {
    match demand {
        NodeDemand::Column { step, column, keys } => {
            write_tag(writer, WireTag(0_u8));
            enc_step(writer, *step);
            write_u32(writer, WireU32(u32::from(*column)));
            write_slice(writer, keys, enc_crossing_key);
        }
        NodeDemand::Children(inner, extent) => {
            write_tag(writer, WireTag(1_u8));
            enc_node_demand(writer, inner);
            enc_extent(writer, *extent);
        }
        NodeDemand::Below(inner, extent) => {
            write_tag(writer, WireTag(2_u8));
            enc_node_demand(writer, inner);
            enc_extent(writer, *extent);
        }
        NodeDemand::Above(inner, extent) => {
            write_tag(writer, WireTag(3_u8));
            enc_node_demand(writer, inner);
            enc_extent(writer, *extent);
        }
        NodeDemand::Union(items) => {
            write_tag(writer, WireTag(4_u8));
            write_slice(writer, items, enc_node_demand);
        }
    }
}

/// Read [`NodeDemand`] with bounded nesting depth.
fn dec_node_demand(
    reader: &mut WireReader<'_>,
    depth: WireDepth,
) -> Result<NodeDemand, PackDecodeFault> {
    let next = descend_depth(depth)?;
    match read_tag(reader)?.0 {
        0_u8 => Ok(NodeDemand::Column {
            step: dec_step(reader)?,
            column: ColumnNumber::from(read_u32(reader)?.0),
            keys: read_vec(reader, dec_crossing_key)?,
        }),
        1_u8 => Ok(NodeDemand::Children(
            Box::new(dec_node_demand(reader, next)?),
            dec_extent(reader)?,
        )),
        2_u8 => Ok(NodeDemand::Below(
            Box::new(dec_node_demand(reader, next)?),
            dec_extent(reader)?,
        )),
        3_u8 => Ok(NodeDemand::Above(
            Box::new(dec_node_demand(reader, next)?),
            dec_extent(reader)?,
        )),
        4_u8 => Ok(NodeDemand::Union(read_vec(reader, |cur| {
            dec_node_demand(cur, next)
        })?)),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`Crossing`].
fn enc_crossing(writer: &mut WireWriter, crossing: &Crossing) {
    enc_step(writer, crossing.step);
    write_slice(writer, &crossing.columns.0, |buf, &col| {
        write_u32(buf, WireU32(u32::from(col)));
    });
    write_slice(writer, &crossing.keys, enc_crossing_key);
    match &crossing.bound {
        CrossingBound::All => write_tag(writer, WireTag(0_u8)),
        CrossingBound::KeyedBy { column, nodes } => {
            write_tag(writer, WireTag(1_u8));
            write_u32(writer, WireU32(u32::from(*column)));
            enc_node_demand(writer, nodes);
        }
        CrossingBound::Reachable(nodes) => {
            write_tag(writer, WireTag(2_u8));
            enc_node_demand(writer, nodes);
        }
        CrossingBound::BelowAncestorDomain(step) => {
            write_tag(writer, WireTag(3_u8));
            enc_step(writer, *step);
        }
    }
    enc_subject(writer, crossing.subject);
    enc_shape(writer, &crossing.shape);
}

/// Read [`Crossing`].
fn dec_crossing(reader: &mut WireReader<'_>) -> Result<Crossing, PackDecodeFault> {
    let step = dec_step(reader)?;
    let columns = ColumnSet(
        read_vec(reader, |cur| Ok(ColumnNumber::from(read_u32(cur)?.0)))?.into_boxed_slice(),
    );
    let keys = read_vec(reader, dec_crossing_key)?;
    let bound = match read_tag(reader)?.0 {
        0_u8 => CrossingBound::All,
        1_u8 => CrossingBound::KeyedBy {
            column: ColumnNumber::from(read_u32(reader)?.0),
            nodes: dec_node_demand(reader, WireDepth(0_u8))?,
        },
        2_u8 => CrossingBound::Reachable(dec_node_demand(reader, WireDepth(0_u8))?),
        3_u8 => CrossingBound::BelowAncestorDomain(dec_step(reader)?),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let subject = dec_subject(reader)?;
    let shape = dec_shape(reader)?;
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
fn enc_cut(writer: &mut WireWriter, cut: &RuleCut) {
    match cut {
        RuleCut::FileLocal => write_tag(writer, WireTag(0_u8)),
        RuleCut::ProjectOnly => write_tag(writer, WireTag(1_u8)),
        RuleCut::Split(inner) => {
            write_tag(writer, WireTag(2_u8));
            write_slice(writer, &inner.steps, |buf, &scope| enc_scope(buf, scope));
            write_slice(writer, &inner.crossing, enc_crossing);
            enc_scope(writer, inner.emit);
        }
    }
}

/// Read [`RuleCut`].
fn dec_cut(reader: &mut WireReader<'_>) -> Result<RuleCut, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(RuleCut::FileLocal),
        1_u8 => Ok(RuleCut::ProjectOnly),
        2_u8 => Ok(RuleCut::Split(Cut {
            steps: read_vec(reader, dec_scope)?,
            crossing: read_vec(reader, dec_crossing)?,
            emit: dec_scope(reader)?,
        })),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`RuleSlice`].
fn enc_slice(writer: &mut WireWriter, slice: &RuleSlice) {
    match slice {
        RuleSlice::Unsliced => write_tag(writer, WireTag(0_u8)),
        RuleSlice::Sliced(file) => {
            write_tag(writer, WireTag(1_u8));
            write_slice(writer, &file.relations, |buf, &rel| enc_relation(buf, rel));
            write_slice(writer, &file.steps, |buf, &scope| enc_scope(buf, scope));
        }
    }
}

/// Read [`RuleSlice`].
fn dec_slice(reader: &mut WireReader<'_>) -> Result<RuleSlice, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(RuleSlice::Unsliced),
        1_u8 => Ok(RuleSlice::Sliced(FileSlice {
            relations: read_vec(reader, dec_relation)?,
            steps: read_vec(reader, dec_scope)?,
        })),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`PlanEmit`].
fn enc_plan_emit(writer: &mut WireWriter, emit: &PlanEmit) {
    enc_step(writer, emit.step);
    write_str(writer, WireStr(emit.subject.as_ref()));
    write_slice(writer, &emit.key, |buf, col| {
        write_str(buf, WireStr(col.as_ref()));
    });
    write_u32(writer, WireU32(u32::from(emit.subject_column)));
}

/// Read [`PlanEmit`].
fn dec_plan_emit(reader: &mut WireReader<'_>) -> Result<PlanEmit, PackDecodeFault> {
    Ok(PlanEmit {
        step: dec_step(reader)?,
        subject: EmitSubject::from(read_string(reader)?.0),
        key: read_vec(reader, |cur| Ok(ColumnName::from(read_string(cur)?.0)))?,
        subject_column: ColumnNumber::from(read_u32(reader)?.0),
    })
}

/// Payload encoder used before the frame is checksummed.
#[derive(Debug)]
pub(crate) struct ProgramEncoder<I> {
    /// Root load recorder.
    instruments: I,
    /// Extracts the catalog and plan pool before framing.
    snapshots: ryo_programs::ProgramSnapshots<I>,
    /// Encoder for plans.
    plans: PreparedEncoder<I>,
    /// Encoder for payload.
    payload: PayloadWriter<I>,
    /// Encoder for calls.
    calls: CallEncoder<I>,
}

impl<I: instrumentation::Instruments> ProgramEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            snapshots: ryo_programs::ProgramSnapshots::new(instruments.clone()),
            plans: PreparedEncoder::new(instruments.clone()),
            payload: PayloadWriter::new(instruments.clone()),
            calls: CallEncoder::new(instruments.clone()),
            instruments,
        }
    }

    /// Write [`CompactCatalogSnapshot`].
    fn enc_catalog(&self, writer: &mut WireWriter, catalog: &CompactCatalogSnapshot) {
        write_slice(writer, &catalog.catalog_relations, |buf, rel| {
            write_str(buf, WireStr(rel.name.as_ref()));
            match rel.source {
                RelationSource::Catalog(cat) => {
                    write_tag(buf, WireTag(0_u8));
                    enc_relation(buf, cat);
                }
                RelationSource::Declared => write_tag(buf, WireTag(1_u8)),
                RelationSource::Hosted(host) => {
                    write_tag(buf, WireTag(2_u8));
                    write_u32(buf, WireU32(u32::from(host)));
                }
                RelationSource::Observation(obs) => {
                    write_tag(buf, WireTag(3_u8));
                    write_u32(buf, WireU32(u32::from(obs)));
                }
            }
            enc_shape(buf, &rel.shape);
        });
        self.calls
            .enc_calls(writer, CallPool::Catalog, &catalog.call_pool);
        write_slice(writer, &catalog.planned_rules, |buf, rule| {
            write_u32(buf, WireU32(u32::from(rule.rule_ordinal)));
            write_slice(buf, &rule.pool_steps, |inner, idx| {
                write_u32(inner, WireU32(idx.0));
            });
            match &rule.rule_emit {
                RuleEmit::Unwritten => write_tag(buf, WireTag(0_u8)),
                RuleEmit::Written(plan) => {
                    write_tag(buf, WireTag(1_u8));
                    enc_plan_emit(buf, plan);
                }
            }
            enc_cut(buf, &rule.rule_cut);
            enc_slice(buf, &rule.rule_slice);
            write_slice(buf, &rule.step_scopes, |inner, &scope| {
                enc_scope(inner, scope);
            });
        });
    }

    /// Encode a refusal-free group and release the snapshot before framing.
    pub(crate) fn encode_programs_payload(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<WireOwnedBytes, ryo_programs::ProgramsSnapshotFault> {
        let snap = self.snapshots.snapshot_programs(programs)?;
        Ok(self.instruments.measure(
            concat!(module_path!(), stringify!(::encode_programs_payload)).into(),
            || {
                let mut writer = self
                    .payload
                    .writer_with_bytes(WireBytes(&snap.symbols.bytes.0));
                write_slice(&mut writer, &snap.symbols.ends, |buf, end| {
                    write_u32(buf, WireU32(end.0));
                });
                write_slice(&mut writer, &snap.symbols.reserved, |buf, &id| {
                    write_u32(buf, WireU32(u32::from(id)));
                });
                write_u32(&mut writer, WireU32(u32::from(snap.absent)));
                write_len(&mut writer, WireLen(snap.plans.len()));
                for plan in &snap.plans {
                    self.plans.enc_prepared(&mut writer, plan);
                }
                write_len(&mut writer, WireLen(snap.catalogs.len()));
                for catalog in &snap.catalogs {
                    self.enc_catalog(&mut writer, catalog);
                }
                enc_rule_index(&mut writer, &snap.admitted_index);
                write_slice(&mut writer, &snap.admitted, enc_admitted);
                enc_rule_index(&mut writer, &snap.emit_index);
                write_slice(&mut writer, &snap.emits, enc_plan_emit);
                enc_rule_index(&mut writer, &snap.ordinary_coverage);
                enc_rule_index(&mut writer, &snap.slice_coverage);
                write_slice(&mut writer, &snap.coverages, enc_coverage);
                write_slice(&mut writer, &snap.plan_index, |buf, loc| {
                    write_u32(buf, WireU32(u32::from(loc.rule_ordinal)));
                    enc_count(buf, loc.catalog_index);
                    enc_count(buf, loc.planned_index);
                });
                match &snap.shared_build {
                    OptionalSharedPlan::Absent => write_tag(&mut writer, WireTag(0_u8)),
                    OptionalSharedPlan::Shared(shared) => {
                        write_tag(&mut writer, WireTag(1_u8));
                        write_u32(&mut writer, WireU32(shared.shared_plan_id.0));
                        write_slice(&mut writer, &shared.binding_nodes, |buf, entry| {
                            enc_count(buf, entry.binding.0);
                            write_slice(buf, &entry.node_ids, |inner, &id| {
                                write_u32(inner, WireU32(u32::from(id)));
                            });
                        });
                        write_slice(&mut writer, &shared.loaded_bindings, |buf, entry| {
                            write_u32(buf, WireU32(u32::from(entry.rule_ordinal)));
                            enc_count(buf, entry.binding_number.0);
                            write_u32(buf, WireU32(u32::from(entry.dense_ordinal)));
                        });
                    }
                }
                writer.bytes
            },
        ))
    }
}

/// Read [`CompactCatalogSnapshot`].
fn dec_catalog(reader: &mut WireReader<'_>) -> Result<CompactCatalogSnapshot, PackDecodeFault> {
    let catalog_relations = read_vec(reader, |cur| {
        let name = RelationName::from(read_string(cur)?.0);
        let source = match read_tag(cur)?.0 {
            0_u8 => RelationSource::Catalog(dec_relation(cur)?),
            1_u8 => RelationSource::Declared,
            2_u8 => RelationSource::Hosted(HostedNumber::from(read_u32(cur)?.0)),
            3_u8 => RelationSource::Observation(ObservationBindingId::from(read_u32(cur)?.0)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let shape = dec_shape(cur)?;
        Ok(PlanRelation {
            name,
            source,
            shape,
        })
    })?;
    let call_pool = read_vec(reader, dec_call)?;
    let planned_rules = read_vec(reader, |cur| {
        let rule_ordinal = RuleOrdinal::from(read_u32(cur)?.0);
        let pool_steps = read_vec(cur, |inner| Ok(SnapshotStepIndex(read_u32(inner)?.0)))?;
        let rule_emit = match read_tag(cur)?.0 {
            0_u8 => RuleEmit::Unwritten,
            1_u8 => RuleEmit::Written(dec_plan_emit(cur)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let rule_cut = dec_cut(cur)?;
        let rule_slice = dec_slice(cur)?;
        let step_scopes = read_vec(cur, dec_scope)?;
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
fn enc_admission(writer: &mut WireWriter, admission: Admission) {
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
    write_tag(writer, WireTag(files_tag));
    write_tag(writer, WireTag(slice_tag));
    write_tag(writer, WireTag(inv_tag));
    write_tag(writer, WireTag(layout_tag));
}

/// Read [`Admission`].
fn dec_admission(reader: &mut WireReader<'_>) -> Result<Admission, PackDecodeFault> {
    let file_cells = match read_tag(reader)?.0 {
        0_u8 => HostFiles::Keyed,
        1_u8 => HostFiles::Unkeyed,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let sliced_host = match read_tag(reader)?.0 {
        0_u8 => HostSlicing::Sliced,
        1_u8 => HostSlicing::Unsliced,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let file_inventory = match read_tag(reader)?.0 {
        0_u8 => InventoryNeed::Needed,
        1_u8 => InventoryNeed::Unneeded,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let layout = match read_tag(reader)?.0 {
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
fn enc_rule_index(writer: &mut WireWriter, entries: &[RuleIndexEntry]) {
    write_slice(writer, entries, |buf, entry| {
        write_u32(buf, WireU32(u32::from(entry.rule)));
        enc_count(buf, entry.index);
    });
}

/// Read a [`RuleIndexEntry`] vector.
fn dec_rule_index(reader: &mut WireReader<'_>) -> Result<Vec<RuleIndexEntry>, PackDecodeFault> {
    read_vec(reader, |cur| {
        Ok(RuleIndexEntry {
            rule: RuleOrdinal::from(read_u32(cur)?.0),
            index: dec_count(cur)?,
        })
    })
}

/// Write [`AdmittedRecordSnapshot`].
fn enc_admitted(writer: &mut WireWriter, rec: &AdmittedRecordSnapshot) {
    write_u32(writer, WireU32(rec.plan_id.0));
    write_slice(writer, &rec.rule_bases, |buf, base| {
        write_str(buf, WireStr(base.name.as_ref()));
        write_u32(buf, WireU32(u32::from(base.input)));
        write_u32(buf, WireU32(u32::from(base.node)));
    });
    write_slice(writer, &rec.rule_hosted, |buf, &host| {
        write_u32(buf, WireU32(u32::from(host)));
    });
    enc_admission(writer, rec.rule_admission);
    match &rec.remapped_cut {
        OptionalRuleCut::Absent => write_tag(writer, WireTag(0_u8)),
        OptionalRuleCut::Cut(cut) => {
            write_tag(writer, WireTag(1_u8));
            enc_cut(writer, cut);
        }
    }
}

/// Read [`AdmittedRecordSnapshot`].
fn dec_admitted(reader: &mut WireReader<'_>) -> Result<AdmittedRecordSnapshot, PackDecodeFault> {
    let plan_id = PlanPoolId(read_u32(reader)?.0);
    let rule_bases = read_vec(reader, |cur| {
        Ok(ProgramBase {
            name: RelationName::from(read_string(cur)?.0),
            input: RelationInput::from(read_u32(cur)?.0),
            node: PlanNodeId::from(read_u32(cur)?.0),
        })
    })?;
    let rule_hosted = read_vec(reader, |cur| Ok(HostedNumber::from(read_u32(cur)?.0)))?;
    let rule_admission = dec_admission(reader)?;
    let remapped_cut = match read_tag(reader)?.0 {
        0_u8 => OptionalRuleCut::Absent,
        1_u8 => OptionalRuleCut::Cut(dec_cut(reader)?),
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
fn enc_coverage(writer: &mut WireWriter, cov: &RuleCoverage) {
    enc_scope(writer, cov.emit);
    write_slice(writer, &cov.frontiers, |buf, &step| enc_step(buf, step));
    write_slice(writer, &cov.reads, |buf, name| {
        write_str(buf, WireStr(name.as_ref()));
    });
    write_slice(writer, &cov.negative_file, |buf, name| {
        write_str(buf, WireStr(name.as_ref()));
    });
    write_slice(writer, &cov.negative_project, |buf, name| {
        write_str(buf, WireStr(name.as_ref()));
    });
}

/// Read [`RuleCoverage`].
fn dec_coverage(reader: &mut WireReader<'_>) -> Result<RuleCoverage, PackDecodeFault> {
    Ok(RuleCoverage {
        emit: dec_scope(reader)?,
        frontiers: read_vec(reader, dec_step)?.into_boxed_slice(),
        reads: read_vec(reader, |cur| Ok(RelationName::from(read_string(cur)?.0)))?
            .into_boxed_slice(),
        negative_file: read_vec(reader, |cur| Ok(RelationName::from(read_string(cur)?.0)))?
            .into_boxed_slice(),
        negative_project: read_vec(reader, |cur| Ok(RelationName::from(read_string(cur)?.0)))?
            .into_boxed_slice(),
    })
}

/// Decode a compact binary payload buffer directly into [`ProgramsSnapshot`], verifying exact
/// consumption of every byte.
pub(crate) fn decode_programs_payload(
    raw: WireBytes<'_>,
) -> Result<ProgramsSnapshot, PackDecodeFault> {
    let mut reader = reader_new(raw);
    let symbols = DictionarySnapshot {
        bytes: DictionaryBytes(read_bytes(&mut reader)?.0),
        ends: read_vec(&mut reader, |cur| Ok(SlotEndOffset(read_u32(cur)?.0)))?,
        reserved: read_vec(&mut reader, |cur| Ok(TextId::from(read_u32(cur)?.0)))?,
    };
    let absent = TextId::from(read_u32(&mut reader)?.0);
    let plans = read_vec(&mut reader, dec_prepared)?;
    let catalogs = read_vec(&mut reader, dec_catalog)?;
    let admitted_index = dec_rule_index(&mut reader)?;
    let admitted = read_vec(&mut reader, dec_admitted)?;
    let emit_index = dec_rule_index(&mut reader)?;
    let emits = read_vec(&mut reader, dec_plan_emit)?;
    let ordinary_coverage = dec_rule_index(&mut reader)?;
    let slice_coverage = dec_rule_index(&mut reader)?;
    let coverages = read_vec(&mut reader, dec_coverage)?;
    let plan_index = read_vec(&mut reader, |cur| {
        Ok(PlanLocationSnapshot {
            rule_ordinal: RuleOrdinal::from(read_u32(cur)?.0),
            catalog_index: dec_count(cur)?,
            planned_index: dec_count(cur)?,
        })
    })?;
    let shared_build = match read_tag(&mut reader)?.0 {
        0_u8 => OptionalSharedPlan::Absent,
        1_u8 => OptionalSharedPlan::Shared(SharedLoadedPlanSnapshot {
            shared_plan_id: PlanPoolId(read_u32(&mut reader)?.0),
            binding_nodes: read_vec(&mut reader, |cur| {
                Ok(BindingNodesEntry {
                    binding: BindingNumber(dec_count(cur)?),
                    node_ids: read_vec(cur, |inner| Ok(PlanNodeId::from(read_u32(inner)?.0)))?,
                })
            })?,
            loaded_bindings: read_vec(&mut reader, |cur| {
                Ok(LoadedRuleBindingSnapshot {
                    rule_ordinal: RuleOrdinal::from(read_u32(cur)?.0),
                    binding_number: BindingNumber(dec_count(cur)?),
                    dense_ordinal: RuleOrdinal::from(read_u32(cur)?.0),
                })
            })?,
        }),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    finish_reader(&reader)?;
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
