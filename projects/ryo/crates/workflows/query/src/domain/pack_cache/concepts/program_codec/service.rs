// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive binary wire encoder and decoder for ProgramsSnapshot sharing wire-codec macros and versioned framing across all 13 snapshot tables.

//! Direct binary wire encoding and decoding for [`ProgramsSnapshot`].

use super::super::super::constants::V3_PAYLOAD;
use super::super::super::types::{CallPool, PackDecodeFault, VersionLabel};
use super::super::call_codec::interface::CallCodecServicePort;
use super::super::operator_codec::interface::OperatorCodecServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireLen, WireOwnedBytes, WireStr, WireTag, WireU32,
};
use super::super::prepared_codec::interface::PreparedCodecServicePort;
use super::interface::ProgramCodecServicePort;
use super::types::AdmissionTags;
use crate::domain::pack_cache::types::PackFrameFault;
use instrumentation::Instruments;
use ryo_operators::prepare::types::{
    ColumnSet, HostedNumber, ObservationBindingId, RuleOrdinal, StepScope,
};
use ryo_operators::steps::types::{PlanNodeId, RelationInput};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::{
    Crossing, CrossingBound, CrossingKey, Cut, FileSlice, KeyBytes, NodeDemand, RuleCut, RuleSlice,
};
use ryo_programs::load::types::{
    Admission, HostFiles, HostSlicing, InventoryNeed, LayoutUse, ProgramBase, Programs,
    RuleCoverage,
};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::program_snapshot::types::{
    AdmittedRecordSnapshot, BindingNodesEntry, CompactCatalogSnapshot, CompactPlannedRuleSnapshot,
    LoadedRuleBindingSnapshot, OptionalRuleCut, OptionalSharedPlan, PlanLocationSnapshot,
    PlanPoolId, ProgramsSnapshot, RuleIndexEntry, SharedLoadedPlanSnapshot, SnapshotStepIndex,
};
use ryo_relations::catalog::types::NodeExtent;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::types::{DictionaryBytes, DictionarySnapshot, SlotEndOffset};
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::ColumnName;

/// Write a discriminant tag via the bound wire codec.
macro_rules! put_tag {
    ($self:expr, $encoded:expr, $tag:expr) => {
        $self
            .format
            .encoding
            .wire
            .write_tag($encoded, WireTag($tag))
    };
}
/// Read a discriminant tag via the bound wire codec.
macro_rules! get_tag {
    ($self:expr, $unread:expr) => {
        $self.format.encoding.wire.read_tag($unread)?.0
    };
}
/// Write a `u32` field via the bound wire codec.
macro_rules! put_u32 {
    ($self:expr, $encoded:expr, $value:expr) => {
        $self
            .format
            .encoding
            .wire
            .write_u32($encoded, WireU32($value))
    };
}
/// Read a `u32` field via the bound wire codec.
macro_rules! get_u32 {
    ($self:expr, $unread:expr) => {
        $self.format.encoding.wire.read_u32($unread)?.0
    };
}
/// Write a collection length prefix via the bound wire codec.
macro_rules! put_len {
    ($self:expr, $encoded:expr, $len:expr) => {
        $self
            .format
            .encoding
            .wire
            .write_len($encoded, WireLen($len))
    };
}
/// Read a length-prefixed vector using a bounded header capacity.
macro_rules! read_vec {
    ($self:expr, $unread:expr, $elem:expr) => {{
        let header = $self.format.encoding.wire.read_vec_header($unread)?;
        let mut out = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            out.push($elem);
        }
        out
    }};
}

/// Decode four binary pack flags into an [`Admission`] policy.
fn decode_admission_tags(tags: AdmissionTags) -> Result<Admission, PackDecodeFault> {
    fn pick<T>(tag: WireTag, zero: T, one: T) -> Result<T, PackDecodeFault> {
        match tag.0 {
            0_u8 => Ok(zero),
            1_u8 => Ok(one),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
    let [files_tag, slice_tag, inv_tag, layout_tag] = tags.0;
    Ok(Admission {
        file_cells: pick(files_tag, HostFiles::Keyed, HostFiles::Unkeyed)?,
        sliced_host: pick(slice_tag, HostSlicing::Sliced, HostSlicing::Unsliced)?,
        file_inventory: pick(inv_tag, InventoryNeed::Needed, InventoryNeed::Unneeded)?,
        layout: pick(layout_tag, LayoutUse::Proved, LayoutUse::Unproved)?,
    })
}

/// Test-only bridge exposing [`decode_admission_tags`] to sibling unit tests.
#[cfg(test)]
pub(super) fn test_decode_admission_tags(
    tags: AdmissionTags,
) -> Result<Admission, PackDecodeFault> {
    decode_admission_tags(tags)
}

/// [`ProgramCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct ProgramCodecService<I, ProgramPlanFormat> {
    /// Recorder supplied by the composition root.
    instruments: I,
    /// Plan format.
    format: ProgramPlanFormat,
}
/// Wire format.
#[derive(Clone)]
pub(super) struct ProgramWireFormat<W, O> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
}
/// `ProgramInstructions`.
#[derive(Clone)]
pub(super) struct ProgramInstructions<L, D> {
    /// Logical and prepared operator calls.
    calls: L,
    /// Physical plans attached to this group.
    plans: D,
}
/// Plan pools.
#[derive(Clone)]
pub(super) struct ProgramPlanPools<ProgramInstructions, X> {
    /// `ProgramInstructions`.
    instructions: ProgramInstructions,
    /// Extracts the persistable representation of compiled programs.
    snapshots: X,
}
/// Plan format.
#[derive(Clone)]
pub(super) struct ProgramPlanFormat<ProgramWireFormat, ProgramPlanPools> {
    /// Wire format.
    encoding: ProgramWireFormat,
    /// Plan pools.
    pools: ProgramPlanPools,
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    L: CallCodecServicePort<Instruments = I>,
    D: PreparedCodecServicePort<Instruments = I>,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync,
    I: Instruments,
>
    ProgramCodecService<
        I,
        ProgramPlanFormat<ProgramWireFormat<W, O>, ProgramPlanPools<ProgramInstructions<L, D>, X>>,
    >
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(
        wire: W,
        operators: O,
        calls: L,
        plans: D,
        snapshots: X,
        instruments: I,
    ) -> Self {
        Self {
            instruments,
            format: ProgramPlanFormat {
                encoding: ProgramWireFormat { wire, operators },
                pools: ProgramPlanPools {
                    instructions: ProgramInstructions { calls, plans },
                    snapshots,
                },
            },
        }
    }

    /// Write a slice of `u32`-convertible values.
    fn put_u32s<T>(&self, encoded: &mut WireOwnedBytes, values: &[T])
    where
        T: Copy + Into<u32>,
    {
        put_len!(self, encoded, values.len());
        for &value in values {
            put_u32!(self, encoded, value.into());
        }
    }

    /// Read a vector of values converted from `u32`.
    fn get_u32s<T>(&self, unread: &mut WireBytes<'_>) -> Result<Vec<T>, PackDecodeFault>
    where
        T: From<u32>,
    {
        Ok(read_vec!(self, unread, T::from(get_u32!(self, unread))))
    }

    /// Write a slice of string-view values.
    fn put_strs<T>(&self, encoded: &mut WireOwnedBytes, values: &[T])
    where
        T: AsRef<str>,
    {
        put_len!(self, encoded, values.len());
        for value in values {
            self.format
                .encoding
                .wire
                .write_str(encoded, WireStr(value.as_ref()));
        }
    }

    /// Read a vector of values converted from `String`.
    fn get_strs<T>(&self, unread: &mut WireBytes<'_>) -> Result<Vec<T>, PackDecodeFault>
    where
        T: From<String>,
    {
        Ok(read_vec!(
            self,
            unread,
            T::from(self.format.encoding.wire.read_string(unread)?.0)
        ))
    }

    /// Write a slice of [`StepScope`]s.
    fn enc_scopes(&self, encoded: &mut WireOwnedBytes, scopes: &[StepScope]) {
        put_len!(self, encoded, scopes.len());
        for &scope in scopes {
            self.format
                .pools
                .instructions
                .plans
                .enc_scope(encoded, scope);
        }
    }

    /// Read a vector of [`StepScope`]s.
    fn dec_scopes(&self, unread: &mut WireBytes<'_>) -> Result<Vec<StepScope>, PackDecodeFault> {
        Ok(read_vec!(
            self,
            unread,
            self.format.pools.instructions.plans.dec_scope(unread)?
        ))
    }

    /// Write [`NodeExtent`].
    fn enc_extent(&self, encoded: &mut WireOwnedBytes, extent: NodeExtent) {
        put_tag!(self, encoded, u8::from(matches!(extent, NodeExtent::Own)));
    }

    /// Read [`NodeExtent`].
    fn dec_extent(&self, unread: &mut WireBytes<'_>) -> Result<NodeExtent, PackDecodeFault> {
        match get_tag!(self, unread) {
            0_u8 => Ok(NodeExtent::Embedded),
            1_u8 => Ok(NodeExtent::Own),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`CrossingKey`].
    fn enc_crossing_key(&self, encoded: &mut WireOwnedBytes, key: &CrossingKey) {
        put_u32!(self, encoded, u32::from(key.column));
        let raw: &[u8] = TextBytes::from(&key.text).into();
        self.format
            .encoding
            .wire
            .write_bytes(encoded, WireBytes(raw));
    }

    /// Read [`CrossingKey`].
    fn dec_crossing_key(&self, unread: &mut WireBytes<'_>) -> Result<CrossingKey, PackDecodeFault> {
        let column = ColumnNumber::from(get_u32!(self, unread));
        let raw = self.format.encoding.wire.read_bytes(unread)?.0;
        Ok(CrossingKey {
            column,
            text: KeyBytes::from(TextBytes::from(raw.as_slice())),
        })
    }

    /// Write a slice of [`CrossingKey`]s.
    fn enc_crossing_keys(&self, encoded: &mut WireOwnedBytes, keys: &[CrossingKey]) {
        put_len!(self, encoded, keys.len());
        for item in keys {
            self.enc_crossing_key(encoded, item);
        }
    }

    /// Read a vector of [`CrossingKey`]s.
    fn dec_crossing_keys(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<Vec<CrossingKey>, PackDecodeFault> {
        Ok(read_vec!(self, unread, self.dec_crossing_key(unread)?))
    }

    /// Write [`NodeDemand`].
    fn enc_node_demand(&self, encoded: &mut WireOwnedBytes, demand: &NodeDemand) {
        match demand {
            NodeDemand::Column { step, column, keys } => {
                put_tag!(self, encoded, 0_u8);
                self.format.encoding.operators.enc_step(encoded, *step);
                put_u32!(self, encoded, u32::from(*column));
                self.enc_crossing_keys(encoded, keys);
            }
            NodeDemand::Children(inner, extent) => {
                put_tag!(self, encoded, 1_u8);
                self.enc_node_demand(encoded, inner);
                self.enc_extent(encoded, *extent);
            }
            NodeDemand::Below(inner, extent) => {
                put_tag!(self, encoded, 2_u8);
                self.enc_node_demand(encoded, inner);
                self.enc_extent(encoded, *extent);
            }
            NodeDemand::Above(inner, extent) => {
                put_tag!(self, encoded, 3_u8);
                self.enc_node_demand(encoded, inner);
                self.enc_extent(encoded, *extent);
            }
            NodeDemand::Union(items) => {
                put_tag!(self, encoded, 4_u8);
                put_len!(self, encoded, items.len());
                for item in items {
                    self.enc_node_demand(encoded, item);
                }
            }
        }
    }

    /// Read [`NodeDemand`] with bounded nesting depth.
    fn dec_node_demand(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<NodeDemand, PackDecodeFault> {
        let next = self.format.encoding.wire.descend_depth(depth)?;
        match get_tag!(self, unread) {
            0_u8 => Ok(NodeDemand::Column {
                step: self.format.encoding.operators.dec_step(unread)?,
                column: ColumnNumber::from(get_u32!(self, unread)),
                keys: self.dec_crossing_keys(unread)?,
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
            4_u8 => Ok(NodeDemand::Union(read_vec!(
                self,
                unread,
                self.dec_node_demand(unread, next)?
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`Crossing`].
    fn enc_crossing(&self, encoded: &mut WireOwnedBytes, crossing: &Crossing) {
        let operators = &self.format.encoding.operators;
        operators.enc_step(encoded, crossing.step);
        self.put_u32s(encoded, &crossing.columns.0);
        self.enc_crossing_keys(encoded, &crossing.keys);
        match &crossing.bound {
            CrossingBound::All => put_tag!(self, encoded, 0_u8),
            CrossingBound::KeyedBy { column, nodes } => {
                put_tag!(self, encoded, 1_u8);
                put_u32!(self, encoded, u32::from(*column));
                self.enc_node_demand(encoded, nodes);
            }
            CrossingBound::Reachable(nodes) => {
                put_tag!(self, encoded, 2_u8);
                self.enc_node_demand(encoded, nodes);
            }
            CrossingBound::BelowAncestorDomain(step) => {
                put_tag!(self, encoded, 3_u8);
                operators.enc_step(encoded, *step);
            }
        }
        self.format
            .pools
            .instructions
            .plans
            .enc_subject(encoded, crossing.subject);
        operators.enc_shape(encoded, &crossing.shape);
    }

    /// Read [`Crossing`].
    fn dec_crossing(&self, unread: &mut WireBytes<'_>) -> Result<Crossing, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let step = operators.dec_step(unread)?;
        let columns = ColumnSet(self.get_u32s(unread)?.into_boxed_slice());
        let keys = self.dec_crossing_keys(unread)?;
        let bound = match get_tag!(self, unread) {
            0_u8 => CrossingBound::All,
            1_u8 => CrossingBound::KeyedBy {
                column: ColumnNumber::from(get_u32!(self, unread)),
                nodes: self.dec_node_demand(unread, WireDepth(0_u8))?,
            },
            2_u8 => CrossingBound::Reachable(self.dec_node_demand(unread, WireDepth(0_u8))?),
            3_u8 => CrossingBound::BelowAncestorDomain(operators.dec_step(unread)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let subject = self.format.pools.instructions.plans.dec_subject(unread)?;
        let shape = operators.dec_shape(unread)?;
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
            RuleCut::FileLocal => put_tag!(self, encoded, 0_u8),
            RuleCut::ProjectOnly => put_tag!(self, encoded, 1_u8),
            RuleCut::Split(inner) => {
                put_tag!(self, encoded, 2_u8);
                self.enc_scopes(encoded, &inner.steps);
                put_len!(self, encoded, inner.crossing.len());
                for item in &inner.crossing {
                    self.enc_crossing(encoded, item);
                }
                self.format
                    .pools
                    .instructions
                    .plans
                    .enc_scope(encoded, inner.emit);
            }
        }
    }

    /// Read [`RuleCut`].
    fn dec_cut(&self, unread: &mut WireBytes<'_>) -> Result<RuleCut, PackDecodeFault> {
        match get_tag!(self, unread) {
            0_u8 => Ok(RuleCut::FileLocal),
            1_u8 => Ok(RuleCut::ProjectOnly),
            2_u8 => Ok(RuleCut::Split(Cut {
                steps: self.dec_scopes(unread)?,
                crossing: read_vec!(self, unread, self.dec_crossing(unread)?),
                emit: self.format.pools.instructions.plans.dec_scope(unread)?,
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
            RuleSlice::Unsliced => put_tag!(self, encoded, 0_u8),
            RuleSlice::Sliced(file) => {
                put_tag!(self, encoded, 1_u8);
                put_len!(self, encoded, file.relations.len());
                for &rel in &file.relations {
                    self.format.encoding.operators.enc_relation(encoded, rel)?;
                }
                self.enc_scopes(encoded, &file.steps);
            }
        }
        Ok(())
    }

    /// Read [`RuleSlice`].
    fn dec_slice(&self, unread: &mut WireBytes<'_>) -> Result<RuleSlice, PackDecodeFault> {
        match get_tag!(self, unread) {
            0_u8 => Ok(RuleSlice::Unsliced),
            1_u8 => Ok(RuleSlice::Sliced(FileSlice {
                relations: read_vec!(
                    self,
                    unread,
                    self.format.encoding.operators.dec_relation(unread)?
                ),
                steps: self.dec_scopes(unread)?,
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`PlanEmit`].
    fn enc_plan_emit(&self, encoded: &mut WireOwnedBytes, emit: &PlanEmit) {
        self.format.encoding.operators.enc_step(encoded, emit.step);
        self.format
            .encoding
            .wire
            .write_str(encoded, WireStr(emit.subject.as_ref()));
        self.put_strs(encoded, &emit.key);
        put_u32!(self, encoded, u32::from(emit.subject_column));
    }

    /// Read [`PlanEmit`].
    fn dec_plan_emit(&self, unread: &mut WireBytes<'_>) -> Result<PlanEmit, PackDecodeFault> {
        let step = self.format.encoding.operators.dec_step(unread)?;
        let subject = EmitSubject::from(self.format.encoding.wire.read_string(unread)?.0);
        let key: Vec<ColumnName> = self.get_strs(unread)?;
        Ok(PlanEmit {
            step,
            subject,
            key,
            subject_column: ColumnNumber::from(get_u32!(self, unread)),
        })
    }

    /// Write [`CompactCatalogSnapshot`].
    fn enc_catalog(
        &self,
        encoded: &mut WireOwnedBytes,
        catalog: &CompactCatalogSnapshot,
    ) -> Result<(), PackFrameFault> {
        let operators = &self.format.encoding.operators;
        put_len!(self, encoded, catalog.catalog_relations.len());
        for rel in &catalog.catalog_relations {
            self.format
                .encoding
                .wire
                .write_str(encoded, WireStr(rel.name.as_ref()));
            match rel.source {
                RelationSource::Catalog(cat) => {
                    put_tag!(self, encoded, 0_u8);
                    operators.enc_relation(encoded, cat)?;
                }
                RelationSource::Declared => put_tag!(self, encoded, 1_u8),
                RelationSource::Hosted(host) => {
                    put_tag!(self, encoded, 2_u8);
                    put_u32!(self, encoded, u32::from(host));
                }
                RelationSource::Observation(obs) => {
                    put_tag!(self, encoded, 3_u8);
                    put_u32!(self, encoded, u32::from(obs));
                }
            }
            operators.enc_shape(encoded, &rel.shape);
        }
        self.format.pools.instructions.calls.enc_calls(
            encoded,
            CallPool::Catalog,
            &catalog.call_pool,
        );
        put_len!(self, encoded, catalog.planned_rules.len());
        for rule in &catalog.planned_rules {
            put_u32!(self, encoded, u32::from(rule.rule_ordinal));
            put_len!(self, encoded, rule.pool_steps.len());
            for idx in &rule.pool_steps {
                put_u32!(self, encoded, idx.0);
            }
            match &rule.rule_emit {
                RuleEmit::Unwritten => put_tag!(self, encoded, 0_u8),
                RuleEmit::Written(plan) => {
                    put_tag!(self, encoded, 1_u8);
                    self.enc_plan_emit(encoded, plan);
                }
            }
            self.enc_cut(encoded, &rule.rule_cut);
            self.enc_slice(encoded, &rule.rule_slice)?;
            self.enc_scopes(encoded, &rule.step_scopes);
        }
        Ok(())
    }

    /// Read [`CompactCatalogSnapshot`].
    fn dec_catalog(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<CompactCatalogSnapshot, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let catalog_relations = read_vec!(self, unread, {
            let name = RelationName::from(self.format.encoding.wire.read_string(unread)?.0);
            let source = match get_tag!(self, unread) {
                0_u8 => RelationSource::Catalog(operators.dec_relation(unread)?),
                1_u8 => RelationSource::Declared,
                2_u8 => RelationSource::Hosted(HostedNumber::from(get_u32!(self, unread))),
                3_u8 => {
                    RelationSource::Observation(ObservationBindingId::from(get_u32!(self, unread)))
                }
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            PlanRelation {
                name,
                source,
                shape: operators.dec_shape(unread)?,
            }
        });
        let call_pool = read_vec!(
            self,
            unread,
            self.format.pools.instructions.calls.dec_call(unread)?
        );
        let planned_rules = read_vec!(self, unread, {
            let rule_ordinal = RuleOrdinal::from(get_u32!(self, unread));
            let raw_steps: Vec<u32> = self.get_u32s(unread)?;
            let pool_steps = raw_steps.into_iter().map(SnapshotStepIndex).collect();
            let rule_emit = match get_tag!(self, unread) {
                0_u8 => RuleEmit::Unwritten,
                1_u8 => RuleEmit::Written(self.dec_plan_emit(unread)?),
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            CompactPlannedRuleSnapshot {
                rule_ordinal,
                pool_steps,
                rule_emit,
                rule_cut: self.dec_cut(unread)?,
                rule_slice: self.dec_slice(unread)?,
                step_scopes: self.dec_scopes(unread)?,
            }
        });
        Ok(CompactCatalogSnapshot {
            catalog_relations,
            call_pool,
            planned_rules,
        })
    }

    /// Write a [`RuleIndexEntry`] slice.
    fn enc_rule_index(&self, encoded: &mut WireOwnedBytes, entries: &[RuleIndexEntry]) {
        put_len!(self, encoded, entries.len());
        for entry in entries {
            put_u32!(self, encoded, u32::from(entry.rule));
            self.format
                .encoding
                .operators
                .enc_count(encoded, entry.index);
        }
    }

    /// Read a [`RuleIndexEntry`] vector.
    fn dec_rule_index(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<Vec<RuleIndexEntry>, PackDecodeFault> {
        Ok(read_vec!(
            self,
            unread,
            RuleIndexEntry {
                rule: RuleOrdinal::from(get_u32!(self, unread)),
                index: self.format.encoding.operators.dec_count(unread)?,
            }
        ))
    }

    /// Write [`AdmittedRecordSnapshot`].
    fn enc_admitted(&self, encoded: &mut WireOwnedBytes, rec: &AdmittedRecordSnapshot) {
        let wire = &self.format.encoding.wire;
        put_u32!(self, encoded, rec.plan_id.0);
        put_len!(self, encoded, rec.rule_bases.len());
        for base in &rec.rule_bases {
            wire.write_str(encoded, WireStr(base.name.as_ref()));
            put_u32!(self, encoded, u32::from(base.input));
            put_u32!(self, encoded, u32::from(base.node));
        }
        self.put_u32s(encoded, &rec.rule_hosted);
        for tag in AdmissionTags::from(rec.rule_admission).0 {
            wire.write_tag(encoded, tag);
        }
        match &rec.remapped_cut {
            OptionalRuleCut::Absent => put_tag!(self, encoded, 0_u8),
            OptionalRuleCut::Cut(cut) => {
                put_tag!(self, encoded, 1_u8);
                self.enc_cut(encoded, cut);
            }
        }
    }

    /// Read [`AdmittedRecordSnapshot`].
    fn dec_admitted(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<AdmittedRecordSnapshot, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        let plan_id = PlanPoolId(get_u32!(self, unread));
        let rule_bases = read_vec!(
            self,
            unread,
            ProgramBase {
                name: RelationName::from(wire.read_string(unread)?.0),
                input: RelationInput::from(get_u32!(self, unread)),
                node: PlanNodeId::from(get_u32!(self, unread)),
            }
        );
        let rule_hosted = self.get_u32s(unread)?;
        let rule_admission = decode_admission_tags(AdmissionTags([
            wire.read_tag(unread)?,
            wire.read_tag(unread)?,
            wire.read_tag(unread)?,
            wire.read_tag(unread)?,
        ]))?;
        let remapped_cut = match get_tag!(self, unread) {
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
        self.format
            .pools
            .instructions
            .plans
            .enc_scope(encoded, cov.emit);
        put_len!(self, encoded, cov.frontiers.len());
        for &step in &cov.frontiers {
            self.format.encoding.operators.enc_step(encoded, step);
        }
        self.put_strs(encoded, &cov.reads);
        self.put_strs(encoded, &cov.negative_file);
        self.put_strs(encoded, &cov.negative_project);
    }

    /// Read [`RuleCoverage`].
    fn dec_coverage(&self, unread: &mut WireBytes<'_>) -> Result<RuleCoverage, PackDecodeFault> {
        Ok(RuleCoverage {
            emit: self.format.pools.instructions.plans.dec_scope(unread)?,
            frontiers: read_vec!(
                self,
                unread,
                self.format.encoding.operators.dec_step(unread)?
            )
            .into_boxed_slice(),
            reads: self.get_strs(unread)?.into_boxed_slice(),
            negative_file: self.get_strs(unread)?.into_boxed_slice(),
            negative_project: self.get_strs(unread)?.into_boxed_slice(),
        })
    }
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    L: CallCodecServicePort<Instruments = I>,
    D: PreparedCodecServicePort<Instruments = I>,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync,
    I: Instruments,
> ProgramCodecServicePort
    for ProgramCodecService<
        I,
        ProgramPlanFormat<ProgramWireFormat<W, O>, ProgramPlanPools<ProgramInstructions<L, D>, X>>,
    >
{
    type Instruments = I;
    const PAYLOAD_VERSION: VersionLabel = VersionLabel(V3_PAYLOAD);

    fn encode_programs_payload(
        &self,
        programs: &Programs,
    ) -> Result<WireOwnedBytes, PackFrameFault> {
        let operators = &self.format.encoding.operators;
        // Snapshot extraction owns its own outcome. Only count wire encoding
        // after a persistable snapshot exists, including any ordinal failures.
        let snap = self
            .format
            .pools
            .snapshots
            .snapshot_programs(programs)
            .map_err(|_err| PackFrameFault::SnapshotRefused)?;
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::encode_programs_payload)).into(),
            || {
                let mut encoded = self
                    .format
                    .encoding
                    .wire
                    .writer_with_bytes(WireBytes(&snap.symbols.bytes.0));
                put_len!(self, &mut encoded, snap.symbols.ends.len());
                for end in &snap.symbols.ends {
                    put_u32!(self, &mut encoded, end.0);
                }
                self.put_u32s(&mut encoded, &snap.symbols.reserved);
                put_u32!(self, &mut encoded, u32::from(snap.absent));
                put_len!(self, &mut encoded, snap.plans.len());
                for plan in &snap.plans {
                    self.format
                        .pools
                        .instructions
                        .plans
                        .enc_prepared(&mut encoded, plan)?;
                }
                put_len!(self, &mut encoded, snap.catalogs.len());
                for catalog in &snap.catalogs {
                    self.enc_catalog(&mut encoded, catalog)?;
                }
                self.enc_rule_index(&mut encoded, &snap.admitted_index);
                put_len!(self, &mut encoded, snap.admitted.len());
                for item in &snap.admitted {
                    self.enc_admitted(&mut encoded, item);
                }
                self.enc_rule_index(&mut encoded, &snap.emit_index);
                put_len!(self, &mut encoded, snap.emits.len());
                for item in &snap.emits {
                    self.enc_plan_emit(&mut encoded, item);
                }
                self.enc_rule_index(&mut encoded, &snap.ordinary_coverage);
                self.enc_rule_index(&mut encoded, &snap.slice_coverage);
                put_len!(self, &mut encoded, snap.coverages.len());
                for item in &snap.coverages {
                    self.enc_coverage(&mut encoded, item);
                }
                put_len!(self, &mut encoded, snap.plan_index.len());
                for loc in &snap.plan_index {
                    put_u32!(self, &mut encoded, u32::from(loc.rule_ordinal));
                    operators.enc_count(&mut encoded, loc.catalog_index);
                    operators.enc_count(&mut encoded, loc.planned_index);
                }
                match &snap.shared_build {
                    OptionalSharedPlan::Absent => put_tag!(self, &mut encoded, 0_u8),
                    OptionalSharedPlan::Shared(shared) => {
                        put_tag!(self, &mut encoded, 1_u8);
                        put_u32!(self, &mut encoded, shared.shared_plan_id.0);
                        put_len!(self, &mut encoded, shared.binding_nodes.len());
                        for entry in &shared.binding_nodes {
                            operators.enc_count(&mut encoded, entry.binding.0);
                            self.put_u32s(&mut encoded, &entry.node_ids);
                        }
                        put_len!(self, &mut encoded, shared.loaded_bindings.len());
                        for entry in &shared.loaded_bindings {
                            put_u32!(self, &mut encoded, u32::from(entry.rule_ordinal));
                            operators.enc_count(&mut encoded, entry.binding_number.0);
                            put_u32!(self, &mut encoded, u32::from(entry.dense_ordinal));
                        }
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
        let operators = &self.format.encoding.operators;
        let wire = &self.format.encoding.wire;
        let mut unread = raw;
        let symbols = DictionarySnapshot {
            bytes: DictionaryBytes(wire.read_bytes(&mut unread)?.0),
            ends: self
                .get_u32s(&mut unread)?
                .into_iter()
                .map(SlotEndOffset)
                .collect(),
            reserved: self.get_u32s(&mut unread)?,
        };
        let absent = TextId::from(get_u32!(self, &mut unread));
        let plans = read_vec!(
            self,
            &mut unread,
            self.format
                .pools
                .instructions
                .plans
                .dec_prepared(&mut unread)?
        );
        let catalogs = read_vec!(self, &mut unread, self.dec_catalog(&mut unread)?);
        let admitted_index = self.dec_rule_index(&mut unread)?;
        let admitted = read_vec!(self, &mut unread, self.dec_admitted(&mut unread)?);
        let emit_index = self.dec_rule_index(&mut unread)?;
        let emits = read_vec!(self, &mut unread, self.dec_plan_emit(&mut unread)?);
        let ordinary_coverage = self.dec_rule_index(&mut unread)?;
        let slice_coverage = self.dec_rule_index(&mut unread)?;
        let coverages = read_vec!(self, &mut unread, self.dec_coverage(&mut unread)?);
        let plan_index = read_vec!(
            self,
            &mut unread,
            PlanLocationSnapshot {
                rule_ordinal: RuleOrdinal::from(get_u32!(self, &mut unread)),
                catalog_index: operators.dec_count(&mut unread)?,
                planned_index: operators.dec_count(&mut unread)?,
            }
        );
        let shared_build = match get_tag!(self, &mut unread) {
            0_u8 => OptionalSharedPlan::Absent,
            1_u8 => OptionalSharedPlan::Shared(SharedLoadedPlanSnapshot {
                shared_plan_id: PlanPoolId(get_u32!(self, &mut unread)),
                binding_nodes: read_vec!(
                    self,
                    &mut unread,
                    BindingNodesEntry {
                        binding: BindingNumber(operators.dec_count(&mut unread)?),
                        node_ids: self.get_u32s(&mut unread)?,
                    }
                ),
                loaded_bindings: read_vec!(
                    self,
                    &mut unread,
                    LoadedRuleBindingSnapshot {
                        rule_ordinal: RuleOrdinal::from(get_u32!(self, &mut unread)),
                        binding_number: BindingNumber(operators.dec_count(&mut unread)?),
                        dense_ordinal: RuleOrdinal::from(get_u32!(self, &mut unread)),
                    }
                ),
            }),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        wire.check_exhausted(unread)?;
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
