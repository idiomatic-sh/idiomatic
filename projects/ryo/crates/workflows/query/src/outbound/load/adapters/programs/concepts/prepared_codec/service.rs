//! Direct binary wire encoding and decoding for [`PreparedSnapshot`].

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{
    WireLen, WireReader, WireStr, WireTag, WireU8, WireU16, WireU32, WireU64, WireWriter,
};
use ryo_operators::{
    BoundNodeSnapshot, BoundObservationPlace, BoundSource, CallPoolId, ColumnOrigin, ColumnSet,
    ConsumersSnapshot, Demand, EmissionModeSnapshot, FaultRiskSnapshot, FileDomainSnapshot,
    FrontierPlace, Gate, GlobByteOffset, GlobPoolEntry, HostedNumber, InputDemand, InputNumber,
    InputSet, InterpretedGlobSnapshot, MultiplicityBlindnessSnapshot, NodeProfileSnapshot,
    ObservationBindingId, OptionalNodeFault, OptionalPreparedStep, PartitionSubgraphSnapshot,
    PatternString, PlanNodeId, PreparedSnapshot, ProbeReachabilitySnapshot, ProducerSnapshot,
    RelationDepsMask, RelationInput, RelationOverflowSnapshot, RowFailure, RuleDemandSnapshot,
    RuleFault, RuleOrdinal, ScanSelectivitySnapshot, ShapePoolId, SnapshotWord, SourceOrdinal,
    StepScope, StepSummary, StepTest, StopDepsSnapshot, StopFlagsBits, SubgraphWeightValue,
    SubjectScope, TraversalCostSnapshot, TreeForm, WordList,
};
use ryo_symbols::TextId;
use ryo_table::{CellWord, ColumnNumber};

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

use super::super::call_codec::service::CallCodec;
use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;
use super::super::prefix_codec::service::PrefixCodec;
use super::super::step_codec::service::StepCodec;

/// Binary wire codec for [`ryo_operators::PreparedSnapshot`].
pub(in crate::outbound::load) trait PreparedCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write [`StepScope`].
    fn enc_scope(&self, writer: &mut WireWriter, scope: StepScope);
    /// Read [`StepScope`].
    fn dec_scope(&self, reader: &mut WireReader<'_>) -> Result<StepScope, PackDecodeFault>;
    /// Write [`SubjectScope`].
    fn enc_subject(&self, writer: &mut WireWriter, scope: SubjectScope);
    /// Read [`SubjectScope`].
    fn dec_subject(&self, reader: &mut WireReader<'_>) -> Result<SubjectScope, PackDecodeFault>;
    /// Write [`PreparedSnapshot`].
    fn enc_prepared(&self, writer: &mut WireWriter, snap: &PreparedSnapshot);
    /// Read [`PreparedSnapshot`].
    fn dec_prepared(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<PreparedSnapshot, PackDecodeFault>;
}

/// [`PreparedCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct PreparedCodecService<W, O, L, S, P, I> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
    /// Logical and prepared operator calls.
    calls: L,
    /// Prepared operations and scalar expressions.
    steps: S,
    /// Syntax prefixes shared by the plan.
    prefixes: P,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    L: CallCodec<Instruments = I>,
    S: StepCodec<Instruments = I>,
    P: PrefixCodec<Instruments = I>,
    I: instrumentation::Instruments,
> PreparedCodecService<W, O, L, S, P, I>
{
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(
        wire: W,
        operators: O,
        calls: L,
        steps: S,
        prefixes: P,
        instruments: I,
    ) -> Self {
        Self {
            wire,
            operators,
            calls,
            steps,
            prefixes,
            instruments,
        }
    }

    /// Write [`InputNumber`].
    fn enc_input_num(&self, writer: &mut WireWriter, num: InputNumber) {
        self.wire.write_u64(
            writer,
            WireU64(u64::try_from(usize::from(num)).unwrap_or(u64::MAX)),
        );
    }

    /// Read [`InputNumber`].
    fn dec_input_num(&self, reader: &mut WireReader<'_>) -> Result<InputNumber, PackDecodeFault> {
        let raw = self.wire.read_u64(reader)?.0;
        usize::try_from(raw)
            .map(InputNumber::from)
            .map_err(|_err| PackDecodeFault::InvalidDomain)
    }

    /// Write [`InputDemand`].
    fn enc_demand(&self, writer: &mut WireWriter, demand: &InputDemand) {
        self.wire
            .write_u32(writer, WireU32(u32::from(demand.input)));
        match &demand.demand {
            Demand::Columns(set) => {
                self.wire.write_tag(writer, WireTag(0_u8));
                self.wire.write_slice(writer, &set.0, |buf, &col| {
                    self.wire.write_u32(buf, WireU32(u32::from(col)));
                });
            }
            Demand::Exists => self.wire.write_tag(writer, WireTag(1_u8)),
            Demand::Key { column, key } => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*column)));
                self.wire.write_u64(writer, WireU64(u64::from(*key)));
            }
        }
    }

    /// Read [`InputDemand`].
    fn dec_demand(&self, reader: &mut WireReader<'_>) -> Result<InputDemand, PackDecodeFault> {
        let input = RelationInput::from(self.wire.read_u32(reader)?.0);
        let demand = match self.wire.read_tag(reader)?.0 {
            0_u8 => Demand::Columns(ColumnSet(
                self.wire
                    .read_vec(reader, |cur| {
                        Ok(ColumnNumber::from(self.wire.read_u32(cur)?.0))
                    })?
                    .into_boxed_slice(),
            )),
            1_u8 => Demand::Exists,
            2_u8 => Demand::Key {
                column: ColumnNumber::from(self.wire.read_u32(reader)?.0),
                key: CellWord::from(self.wire.read_u64(reader)?.0),
            },
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(InputDemand { input, demand })
    }

    /// Write [`StepSummary`].
    fn enc_summary(&self, writer: &mut WireWriter, summary: &StepSummary) {
        match &summary.gate {
            Gate::AllOf(set) => {
                self.wire.write_tag(writer, WireTag(0_u8));
                self.wire
                    .write_slice(writer, &set.0, |buf, &num| self.enc_input_num(buf, num));
            }
            Gate::AnyOf(set) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire
                    .write_slice(writer, &set.0, |buf, &num| self.enc_input_num(buf, num));
            }
            Gate::Always => self.wire.write_tag(writer, WireTag(2_u8)),
        }
        match &summary.fails {
            RowFailure::Never => self.wire.write_tag(writer, WireTag(0_u8)),
            RowFailure::OnRows(set) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire
                    .write_slice(writer, &set.0, |buf, &num| self.enc_input_num(buf, num));
            }
            RowFailure::UnlessLocated(col) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*col)));
            }
        }
        self.wire
            .write_slice(writer, &summary.columns, |buf, origin| match *origin {
                ColumnOrigin::Input { input, column } => {
                    self.wire.write_tag(buf, WireTag(0_u8));
                    self.enc_input_num(buf, input);
                    self.wire.write_u32(buf, WireU32(u32::from(column)));
                }
                ColumnOrigin::Made => self.wire.write_tag(buf, WireTag(1_u8)),
            });
        self.wire.write_slice(writer, &summary.tests, |buf, test| {
            self.enc_input_num(buf, test.input);
            self.wire.write_u32(buf, WireU32(u32::from(test.column)));
            self.operators.enc_function(buf, test.function);
            self.wire.write_slice(buf, &test.literals, |inner, &id| {
                self.wire.write_u32(inner, WireU32(u32::from(id)));
            });
        });
    }

    /// Read [`StepSummary`].
    fn dec_summary(&self, reader: &mut WireReader<'_>) -> Result<StepSummary, PackDecodeFault> {
        let gate = match self.wire.read_tag(reader)?.0 {
            0_u8 => Gate::AllOf(InputSet(
                self.wire
                    .read_vec(reader, |cur| self.dec_input_num(cur))?
                    .into_boxed_slice(),
            )),
            1_u8 => Gate::AnyOf(InputSet(
                self.wire
                    .read_vec(reader, |cur| self.dec_input_num(cur))?
                    .into_boxed_slice(),
            )),
            2_u8 => Gate::Always,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let fails = match self.wire.read_tag(reader)?.0 {
            0_u8 => RowFailure::Never,
            1_u8 => RowFailure::OnRows(InputSet(
                self.wire
                    .read_vec(reader, |cur| self.dec_input_num(cur))?
                    .into_boxed_slice(),
            )),
            2_u8 => RowFailure::UnlessLocated(ColumnNumber::from(self.wire.read_u32(reader)?.0)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let columns = self
            .wire
            .read_vec(reader, |cur| match self.wire.read_tag(cur)?.0 {
                0_u8 => Ok(ColumnOrigin::Input {
                    input: self.dec_input_num(cur)?,
                    column: ColumnNumber::from(self.wire.read_u32(cur)?.0),
                }),
                1_u8 => Ok(ColumnOrigin::Made),
                _ => Err(PackDecodeFault::InvalidPayload),
            })?
            .into_boxed_slice();
        let tests = self
            .wire
            .read_vec(reader, |cur| {
                Ok(StepTest {
                    input: self.dec_input_num(cur)?,
                    column: ColumnNumber::from(self.wire.read_u32(cur)?.0),
                    function: self.operators.dec_function(cur)?,
                    literals: self
                        .wire
                        .read_vec(cur, |inner| Ok(TextId::from(self.wire.read_u32(inner)?.0)))?
                        .into_boxed_slice(),
                })
            })?
            .into_boxed_slice();
        Ok(StepSummary {
            gate,
            fails,
            columns,
            tests,
        })
    }

    /// Write [`NodeProfileSnapshot`].
    fn enc_profile(&self, writer: &mut WireWriter, profile: &NodeProfileSnapshot) {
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
        self.wire.write_u8(writer, WireU8(flags));
        self.wire
            .write_u16(writer, WireU16(profile.subgraph_weight.0));
        let mult = match profile.multiplicity_blind {
            MultiplicityBlindnessSnapshot::Observing => 0_u8,
            MultiplicityBlindnessSnapshot::BlindDirectDedup => 1_u8,
            MultiplicityBlindnessSnapshot::Blind => 2_u8,
        };
        self.wire.write_tag(writer, WireTag(mult));
        self.wire
            .write_u64(writer, WireU64(profile.relation_deps_mask.0));
    }

    /// Read [`NodeProfileSnapshot`].
    fn dec_profile(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<NodeProfileSnapshot, PackDecodeFault> {
        let flags = self.wire.read_u8(reader)?.0;
        if (flags & !PROFILE_FLAGS_MASK) != 0_u8 {
            return Err(PackDecodeFault::InvalidDomain);
        }
        let subgraph_weight = SubgraphWeightValue(self.wire.read_u16(reader)?.0);
        let multiplicity_blind = match self.wire.read_tag(reader)?.0 {
            0_u8 => MultiplicityBlindnessSnapshot::Observing,
            1_u8 => MultiplicityBlindnessSnapshot::BlindDirectDedup,
            2_u8 => MultiplicityBlindnessSnapshot::Blind,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let relation_deps_mask = RelationDepsMask(self.wire.read_u64(reader)?.0);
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

    /// Write [`BoundSource`].
    fn enc_source(&self, writer: &mut WireWriter, src: &BoundSource) {
        match src {
            BoundSource::Node(id) => {
                self.wire.write_tag(writer, WireTag(0_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*id)));
            }
            BoundSource::Catalog { relation, slot } => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.operators.enc_relation(writer, *relation);
                self.operators.enc_count(writer, *slot);
            }
            BoundSource::Tree {
                relation,
                slot,
                form,
                columns,
            } => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.operators.enc_relation(writer, *relation);
                self.operators.enc_count(writer, *slot);
                let form_tag = match form {
                    TreeForm::Edges => 0_u8,
                    TreeForm::Elements => 1_u8,
                    TreeForm::Places => 2_u8,
                    TreeForm::TokenLinks => 3_u8,
                };
                self.wire.write_tag(writer, WireTag(form_tag));
                self.wire.write_slice(writer, columns, |buf, &col| {
                    self.wire.write_u32(buf, WireU32(u32::from(col)));
                });
            }
            BoundSource::Other => self.wire.write_tag(writer, WireTag(3_u8)),
        }
    }

    /// Read [`BoundSource`].
    fn dec_source(&self, reader: &mut WireReader<'_>) -> Result<BoundSource, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(BoundSource::Node(PlanNodeId::from(
                self.wire.read_u32(reader)?.0,
            ))),
            1_u8 => Ok(BoundSource::Catalog {
                relation: self.operators.dec_relation(reader)?,
                slot: self.operators.dec_count(reader)?,
            }),
            2_u8 => {
                let relation = self.operators.dec_relation(reader)?;
                let slot = self.operators.dec_count(reader)?;
                let form = match self.wire.read_tag(reader)?.0 {
                    0_u8 => TreeForm::Edges,
                    1_u8 => TreeForm::Elements,
                    2_u8 => TreeForm::Places,
                    3_u8 => TreeForm::TokenLinks,
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                let columns = self
                    .wire
                    .read_vec(reader, |cur| {
                        Ok(ColumnNumber::from(self.wire.read_u32(cur)?.0))
                    })?
                    .into_boxed_slice();
                Ok(BoundSource::Tree {
                    relation,
                    slot,
                    form,
                    columns,
                })
            }
            3_u8 => Ok(BoundSource::Other),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`BoundNodeSnapshot`].
    fn enc_node(&self, writer: &mut WireWriter, node: &BoundNodeSnapshot) {
        self.wire.write_u32(writer, WireU32(node.call_id.0));
        self.wire.write_u32(writer, WireU32(node.shape_id.0));
        self.wire
            .write_slice(writer, &node.node_inputs, |buf, &id| {
                self.wire.write_u32(buf, WireU32(u32::from(id)));
            });
        self.wire
            .write_slice(writer, &node.node_sources, |buf, item| {
                self.enc_source(buf, item);
            });
        self.enc_subject(writer, node.subject_scope);
        self.enc_summary(writer, &node.step_summary);
        let cons = match node.consumer_class {
            ConsumersSnapshot::Unused => 0_u8,
            ConsumersSnapshot::Single => 1_u8,
            ConsumersSnapshot::Shared => 2_u8,
        };
        self.wire.write_tag(writer, WireTag(cons));
        self.operators.enc_count(writer, node.consumers_total);
        self.wire
            .write_slice(writer, &node.node_producers, |buf, prod| match *prod {
                ProducerSnapshot::Node(id) => {
                    self.wire.write_tag(buf, WireTag(0_u8));
                    self.wire.write_u32(buf, WireU32(u32::from(id)));
                }
                ProducerSnapshot::Relation(rel) => {
                    self.wire.write_tag(buf, WireTag(1_u8));
                    self.wire.write_u32(buf, WireU32(u32::from(rel)));
                }
                ProducerSnapshot::Frontier(frontier) => {
                    self.wire.write_tag(buf, WireTag(2_u8));
                    self.wire.write_u32(buf, WireU32(u32::from(frontier.rule)));
                    self.enc_input_num(buf, frontier.input);
                }
                ProducerSnapshot::Hosted(host) => {
                    self.wire.write_tag(buf, WireTag(3_u8));
                    self.wire.write_u32(buf, WireU32(u32::from(host)));
                }
                ProducerSnapshot::Supplied(input) => {
                    self.wire.write_tag(buf, WireTag(4_u8));
                    self.enc_input_num(buf, input);
                }
                ProducerSnapshot::Observation(obs) => {
                    self.wire.write_tag(buf, WireTag(5_u8));
                    self.wire.write_u32(buf, WireU32(u32::from(obs.rule)));
                    self.wire.write_u32(buf, WireU32(u32::from(obs.input)));
                }
            });
        self.wire
            .write_slice(writer, &node.input_shapes, |buf, id| {
                self.wire.write_u32(buf, WireU32(id.0));
            });
        match &node.step_binding {
            OptionalPreparedStep::Absent => self.wire.write_tag(writer, WireTag(0_u8)),
            OptionalPreparedStep::Step(step) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.steps.enc_prepared_step(writer, step);
            }
        }
        match &node.node_fault {
            OptionalNodeFault::Absent => self.wire.write_tag(writer, WireTag(0_u8)),
            OptionalNodeFault::Fault(fault) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.operators.enc_fault(writer, fault);
            }
        }
        self.enc_scope(writer, node.step_lifetime);
        self.enc_profile(writer, &node.node_profile);
        self.wire.write_u8(writer, WireU8(node.node_stop_flags.0));
        match &node.node_stop_deps {
            StopDepsSnapshot::None => self.wire.write_tag(writer, WireTag(0_u8)),
            StopDepsSnapshot::One(id) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*id)));
            }
            StopDepsSnapshot::AnyTwo(lhs, rhs) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*lhs)));
                self.wire.write_u32(writer, WireU32(u32::from(*rhs)));
            }
            StopDepsSnapshot::AnyMany(ids) => {
                self.wire.write_tag(writer, WireTag(3_u8));
                self.wire.write_slice(writer, ids, |buf, &id| {
                    self.wire.write_u32(buf, WireU32(u32::from(id)));
                });
            }
            StopDepsSnapshot::AllOf(ids) => {
                self.wire.write_tag(writer, WireTag(4_u8));
                self.wire.write_slice(writer, ids, |buf, &id| {
                    self.wire.write_u32(buf, WireU32(u32::from(id)));
                });
            }
        }
    }

    /// Read [`BoundNodeSnapshot`].
    fn dec_node(&self, reader: &mut WireReader<'_>) -> Result<BoundNodeSnapshot, PackDecodeFault> {
        let call_id = CallPoolId(self.wire.read_u32(reader)?.0);
        let shape_id = ShapePoolId(self.wire.read_u32(reader)?.0);
        let node_inputs = self.wire.read_vec(reader, |cur| {
            Ok(PlanNodeId::from(self.wire.read_u32(cur)?.0))
        })?;
        let node_sources = self.wire.read_vec(reader, |cur| self.dec_source(cur))?;
        let subject_scope = self.dec_subject(reader)?;
        let step_summary = self.dec_summary(reader)?;
        let consumer_class = match self.wire.read_tag(reader)?.0 {
            0_u8 => ConsumersSnapshot::Unused,
            1_u8 => ConsumersSnapshot::Single,
            2_u8 => ConsumersSnapshot::Shared,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let consumers_total = self.operators.dec_count(reader)?;
        let node_producers =
            self.wire
                .read_vec(reader, |cur| match self.wire.read_tag(cur)?.0 {
                    0_u8 => Ok(ProducerSnapshot::Node(PlanNodeId::from(
                        self.wire.read_u32(cur)?.0,
                    ))),
                    1_u8 => Ok(ProducerSnapshot::Relation(RelationInput::from(
                        self.wire.read_u32(cur)?.0,
                    ))),
                    2_u8 => Ok(ProducerSnapshot::Frontier(FrontierPlace {
                        rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                        input: self.dec_input_num(cur)?,
                    })),
                    3_u8 => Ok(ProducerSnapshot::Hosted(HostedNumber::from(
                        self.wire.read_u32(cur)?.0,
                    ))),
                    4_u8 => Ok(ProducerSnapshot::Supplied(self.dec_input_num(cur)?)),
                    5_u8 => Ok(ProducerSnapshot::Observation(BoundObservationPlace {
                        rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                        input: ObservationBindingId::from(self.wire.read_u32(cur)?.0),
                    })),
                    _ => Err(PackDecodeFault::InvalidPayload),
                })?;
        let input_shapes = self
            .wire
            .read_vec(reader, |cur| Ok(ShapePoolId(self.wire.read_u32(cur)?.0)))?;
        let step_binding = match self.wire.read_tag(reader)?.0 {
            0_u8 => OptionalPreparedStep::Absent,
            1_u8 => OptionalPreparedStep::Step(self.steps.dec_prepared_step(reader)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let node_fault = match self.wire.read_tag(reader)?.0 {
            0_u8 => OptionalNodeFault::Absent,
            1_u8 => OptionalNodeFault::Fault(self.operators.dec_fault(reader)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let step_lifetime = self.dec_scope(reader)?;
        let node_profile = self.dec_profile(reader)?;
        let node_stop_flags = StopFlagsBits(self.wire.read_u8(reader)?.0);
        let node_stop_deps = match self.wire.read_tag(reader)?.0 {
            0_u8 => StopDepsSnapshot::None,
            1_u8 => StopDepsSnapshot::One(PlanNodeId::from(self.wire.read_u32(reader)?.0)),
            2_u8 => StopDepsSnapshot::AnyTwo(
                PlanNodeId::from(self.wire.read_u32(reader)?.0),
                PlanNodeId::from(self.wire.read_u32(reader)?.0),
            ),
            3_u8 => StopDepsSnapshot::AnyMany(self.wire.read_vec(reader, |cur| {
                Ok(PlanNodeId::from(self.wire.read_u32(cur)?.0))
            })?),
            4_u8 => StopDepsSnapshot::AllOf(self.wire.read_vec(reader, |cur| {
                Ok(PlanNodeId::from(self.wire.read_u32(cur)?.0))
            })?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(BoundNodeSnapshot {
            call_id,
            shape_id,
            node_inputs,
            node_sources,
            subject_scope,
            step_summary,
            consumer_class,
            consumers_total,
            node_producers,
            input_shapes,
            step_binding,
            node_fault,
            step_lifetime,
            node_profile,
            node_stop_flags,
            node_stop_deps,
        })
    }
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    L: CallCodec<Instruments = I>,
    S: StepCodec<Instruments = I>,
    P: PrefixCodec<Instruments = I>,
    I: instrumentation::Instruments,
> PreparedCodec for PreparedCodecService<W, O, L, S, P, I>
{
    type Instruments = I;

    fn enc_scope(&self, writer: &mut WireWriter, scope: StepScope) {
        let tag = match scope {
            StepScope::CrossFile => 0_u8,
            StepScope::PerFile => 1_u8,
        };
        self.wire.write_tag(writer, WireTag(tag));
    }

    fn dec_scope(&self, reader: &mut WireReader<'_>) -> Result<StepScope, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(StepScope::CrossFile),
            1_u8 => Ok(StepScope::PerFile),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_subject(&self, writer: &mut WireWriter, scope: SubjectScope) {
        match scope {
            SubjectScope::AllRows => self.wire.write_tag(writer, WireTag(0_u8)),
            SubjectScope::AdmittedBy(col) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_u32(writer, WireU32(u32::from(col)));
            }
        }
    }

    fn dec_subject(&self, reader: &mut WireReader<'_>) -> Result<SubjectScope, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(SubjectScope::AllRows),
            1_u8 => Ok(SubjectScope::AdmittedBy(ColumnNumber::from(
                self.wire.read_u32(reader)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_prepared(&self, writer: &mut WireWriter, snap: &PreparedSnapshot) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_prepared)).into(),
            || {
                self.operators.enc_shapes(writer, &snap.shapes);
                self.wire.write_slice(writer, &snap.regexes, |buf, pat| {
                    self.wire.write_str(buf, WireStr(pat.0.as_str()));
                });
                self.wire.write_slice(writer, &snap.globs, |buf, glob| {
                    self.wire
                        .write_slice(buf, &glob.compiled_patterns, |inner, pat| {
                            self.wire.write_str(inner, WireStr(pat.0.as_str()));
                        });
                    self.wire
                        .write_slice(buf, &glob.interpreted, |inner, item| {
                            self.wire
                                .write_str(inner, WireStr(item.glob_pattern.0.as_str()));
                            self.wire.write_u32(inner, WireU32(item.required_start.0));
                            self.wire.write_u32(inner, WireU32(item.required_end.0));
                        });
                });
                self.calls
                    .enc_calls(writer, CallPool::Prepared, &snap.calls);
                self.wire
                    .write_slice(writer, &snap.symbol_sets, |buf, words| {
                        self.wire.write_slice(buf, &words.0, |inner, word| {
                            self.wire.write_u64(inner, WireU64(word.0));
                        });
                    });
                self.wire.write_len(writer, WireLen(snap.nodes.len()));
                for node in &snap.nodes {
                    self.enc_node(writer, node);
                }
                self.wire.write_slice(writer, &snap.demands, |buf, item| {
                    self.enc_demand(buf, item);
                });
                self.wire
                    .write_slice(writer, &snap.rule_demands, |buf, entry| {
                        self.wire.write_u32(buf, WireU32(u32::from(entry.rule)));
                        self.wire.write_slice(buf, &entry.demands, |buf, item| {
                            self.enc_demand(buf, item);
                        });
                    });
                self.wire.write_slice(writer, &snap.refused, |buf, fault| {
                    self.wire.write_u32(buf, WireU32(u32::from(fault.rule)));
                    self.operators.enc_fault(buf, &fault.fault);
                });
                let emit_tag = match snap.emission {
                    EmissionModeSnapshot::AdHoc => 0_u8,
                    EmissionModeSnapshot::Declared => 1_u8,
                };
                self.wire.write_tag(writer, WireTag(emit_tag));
                self.wire
                    .write_slice(writer, &snap.partition_subgraphs, |buf, sub| {
                        self.wire
                            .write_u32(buf, WireU32(u32::from(sub.target_node)));
                        self.wire
                            .write_u32(buf, WireU32(u32::from(sub.target_column)));
                        self.wire.write_u32(buf, WireU32(u32::from(sub.entry_id)));
                        self.wire.write_u64(
                            buf,
                            WireU64(
                                u64::try_from(usize::from(sub.keyed_source)).unwrap_or(u64::MAX),
                            ),
                        );
                        self.wire.write_u32(buf, WireU32(u32::from(sub.keyed_col)));
                        self.wire
                            .write_slice(buf, &sub.external_nodes, |inner, &id| {
                                self.wire.write_u32(inner, WireU32(u32::from(id)));
                            });
                        self.wire
                            .write_slice(buf, &sub.subgraph_nodes, |inner, &id| {
                                self.wire.write_u32(inner, WireU32(u32::from(id)));
                            });
                    });
                self.prefixes.enc_prefix(writer, &snap.prefix);
            },
        );
    }

    fn dec_prepared(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<PreparedSnapshot, PackDecodeFault> {
        let shapes = self
            .wire
            .read_vec(reader, |cur| self.operators.dec_shape(cur))?;
        let regexes = self.wire.read_vec(reader, |cur| {
            Ok(PatternString(self.wire.read_string(cur)?.0))
        })?;
        let globs = self.wire.read_vec(reader, |cur| {
            Ok(GlobPoolEntry {
                compiled_patterns: self.wire.read_vec(cur, |inner| {
                    Ok(PatternString(self.wire.read_string(inner)?.0))
                })?,
                interpreted: self.wire.read_vec(cur, |inner| {
                    Ok(InterpretedGlobSnapshot {
                        glob_pattern: PatternString(self.wire.read_string(inner)?.0),
                        required_start: GlobByteOffset(self.wire.read_u32(inner)?.0),
                        required_end: GlobByteOffset(self.wire.read_u32(inner)?.0),
                    })
                })?,
            })
        })?;
        let calls = self.wire.read_vec(reader, |cur| self.calls.dec_call(cur))?;
        let symbol_sets = self.wire.read_vec(reader, |cur| {
            Ok(WordList(self.wire.read_vec(cur, |inner| {
                Ok(SnapshotWord(self.wire.read_u64(inner)?.0))
            })?))
        })?;
        let nodes = self.wire.read_vec(reader, |cur| self.dec_node(cur))?;
        let demands = self.wire.read_vec(reader, |cur| self.dec_demand(cur))?;
        let rule_demands = self.wire.read_vec(reader, |cur| {
            Ok(RuleDemandSnapshot {
                rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                demands: self.wire.read_vec(cur, |cur| self.dec_demand(cur))?,
            })
        })?;
        let refused = self.wire.read_vec(reader, |cur| {
            Ok(RuleFault {
                rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                fault: self.operators.dec_fault(cur)?,
            })
        })?;
        let emission = match self.wire.read_tag(reader)?.0 {
            0_u8 => EmissionModeSnapshot::AdHoc,
            1_u8 => EmissionModeSnapshot::Declared,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let partition_subgraphs = self.wire.read_vec(reader, |cur| {
            let target_node = PlanNodeId::from(self.wire.read_u32(cur)?.0);
            let target_column = ColumnNumber::from(self.wire.read_u32(cur)?.0);
            let entry_id = PlanNodeId::from(self.wire.read_u32(cur)?.0);
            let raw_src = self.wire.read_u64(cur)?.0;
            let keyed_source = SourceOrdinal::from(
                usize::try_from(raw_src).map_err(|_err| PackDecodeFault::InvalidDomain)?,
            );
            let keyed_col = ColumnNumber::from(self.wire.read_u32(cur)?.0);
            let external_nodes = self.wire.read_vec(cur, |inner| {
                Ok(PlanNodeId::from(self.wire.read_u32(inner)?.0))
            })?;
            let subgraph_nodes = self.wire.read_vec(cur, |inner| {
                Ok(PlanNodeId::from(self.wire.read_u32(inner)?.0))
            })?;
            Ok(PartitionSubgraphSnapshot {
                target_node,
                target_column,
                entry_id,
                keyed_source,
                keyed_col,
                external_nodes,
                subgraph_nodes,
            })
        })?;
        let prefix = self.prefixes.dec_prefix(reader)?;
        Ok(PreparedSnapshot {
            shapes,
            regexes,
            globs,
            calls,
            symbol_sets,
            nodes,
            demands,
            rule_demands,
            refused,
            emission,
            partition_subgraphs,
            prefix,
        })
    }
}
