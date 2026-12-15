//! Direct binary wire encoding and decoding for [`PreparedSnapshot`].

use super::super::super::types::CallPool;
use super::super::super::types::{PackDecodeFault, PackFrameFault};
use super::super::pack_wire::types::{
    WireBytes, WireLen, WireOwnedBytes, WireStr, WireTag, WireU8, WireU32, WireU64,
};
use ryo_operators::{
    BoundNodeSnapshot, BoundObservationPlace, BoundSource, CallPoolId, ColumnOrigin, ColumnSet,
    ConsumersSnapshot, Demand, EmissionModeSnapshot, FrontierPlace, Gate, GlobByteOffset,
    GlobPoolEntry, HostedNumber, InputDemand, InputNumber, InputSet, InterpretedGlobSnapshot,
    ObservationBindingId, OptionalNodeFault, OptionalPreparedStep, PartitionSubgraphSnapshot,
    PatternString, PlanNodeId, PreparedSnapshot, ProducerSnapshot, RelationInput, RowFailure,
    RuleDemandSnapshot, RuleFault, RuleOrdinal, ShapePoolId, SnapshotWord, SourceOrdinal,
    StepScope, StepSummary, StepTest, StopDepsSnapshot, StopFlagsBits, SubjectScope, TreeForm,
    WordList,
};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::{types::CellWord, schema::ColumnNumber};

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
    fn enc_scope(&self, encoded: &mut WireOwnedBytes, scope: StepScope);
    /// Read [`StepScope`].
    fn dec_scope(&self, unread: &mut WireBytes<'_>) -> Result<StepScope, PackDecodeFault>;
    /// Write [`SubjectScope`].
    fn enc_subject(&self, encoded: &mut WireOwnedBytes, scope: SubjectScope);
    /// Read [`SubjectScope`].
    fn dec_subject(&self, unread: &mut WireBytes<'_>) -> Result<SubjectScope, PackDecodeFault>;
    /// Write [`PreparedSnapshot`].
    fn enc_prepared(
        &self,
        encoded: &mut WireOwnedBytes,
        snap: &PreparedSnapshot,
    ) -> Result<(), PackFrameFault>;
    /// Read [`PreparedSnapshot`].
    fn dec_prepared(&self, unread: &mut WireBytes<'_>)
    -> Result<PreparedSnapshot, PackDecodeFault>;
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
    fn enc_input_num(&self, encoded: &mut WireOwnedBytes, num: InputNumber) {
        self.wire.write_u64(
            encoded,
            WireU64(u64::try_from(usize::from(num)).unwrap_or(u64::MAX)),
        );
    }

    /// Read [`InputNumber`].
    fn dec_input_num(&self, unread: &mut WireBytes<'_>) -> Result<InputNumber, PackDecodeFault> {
        let raw = self.wire.read_u64(unread)?.0;
        usize::try_from(raw)
            .map(InputNumber::from)
            .map_err(|_err| PackDecodeFault::InvalidDomain)
    }

    /// Write [`InputDemand`].
    fn enc_demand(&self, encoded: &mut WireOwnedBytes, demand: &InputDemand) {
        self.wire
            .write_u32(encoded, WireU32(u32::from(demand.input)));
        match &demand.demand {
            Demand::Columns(set) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.wire.write_slice(encoded, &set.0, |buf, &col| {
                    self.wire.write_u32(buf, WireU32(u32::from(col)));
                });
            }
            Demand::Exists => self.wire.write_tag(encoded, WireTag(1_u8)),
            Demand::Key { column, key } => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*column)));
                self.wire.write_u64(encoded, WireU64(u64::from(*key)));
            }
        }
    }

    /// Read [`InputDemand`].
    fn dec_demand(&self, unread: &mut WireBytes<'_>) -> Result<InputDemand, PackDecodeFault> {
        let input = RelationInput::from(self.wire.read_u32(unread)?.0);
        let demand = match self.wire.read_tag(unread)?.0 {
            0_u8 => Demand::Columns(ColumnSet(
                self.wire
                    .read_vec(unread, |cur| {
                        Ok(ColumnNumber::from(self.wire.read_u32(cur)?.0))
                    })?
                    .into_boxed_slice(),
            )),
            1_u8 => Demand::Exists,
            2_u8 => Demand::Key {
                column: ColumnNumber::from(self.wire.read_u32(unread)?.0),
                key: CellWord::from(self.wire.read_u64(unread)?.0),
            },
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(InputDemand { input, demand })
    }

    /// Write [`StepSummary`].
    fn enc_summary(&self, encoded: &mut WireOwnedBytes, summary: &StepSummary) {
        match &summary.gate {
            Gate::AllOf(set) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.wire
                    .write_slice(encoded, &set.0, |buf, &num| self.enc_input_num(buf, num));
            }
            Gate::AnyOf(set) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire
                    .write_slice(encoded, &set.0, |buf, &num| self.enc_input_num(buf, num));
            }
            Gate::Always => self.wire.write_tag(encoded, WireTag(2_u8)),
        }
        match &summary.fails {
            RowFailure::Never => self.wire.write_tag(encoded, WireTag(0_u8)),
            RowFailure::OnRows(set) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire
                    .write_slice(encoded, &set.0, |buf, &num| self.enc_input_num(buf, num));
            }
            RowFailure::UnlessLocated(col) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*col)));
            }
        }
        self.wire
            .write_slice(encoded, &summary.columns, |buf, origin| match *origin {
                ColumnOrigin::Input { input, column } => {
                    self.wire.write_tag(buf, WireTag(0_u8));
                    self.enc_input_num(buf, input);
                    self.wire.write_u32(buf, WireU32(u32::from(column)));
                }
                ColumnOrigin::Made => self.wire.write_tag(buf, WireTag(1_u8)),
            });
        self.wire.write_slice(encoded, &summary.tests, |buf, test| {
            self.enc_input_num(buf, test.input);
            self.wire.write_u32(buf, WireU32(u32::from(test.column)));
            self.operators.enc_function(buf, test.function);
            self.wire.write_slice(buf, &test.literals, |inner, &id| {
                self.wire.write_u32(inner, WireU32(u32::from(id)));
            });
        });
    }

    /// Read [`StepSummary`].
    fn dec_summary(&self, unread: &mut WireBytes<'_>) -> Result<StepSummary, PackDecodeFault> {
        let gate = match self.wire.read_tag(unread)?.0 {
            0_u8 => Gate::AllOf(InputSet(
                self.wire
                    .read_vec(unread, |cur| self.dec_input_num(cur))?
                    .into_boxed_slice(),
            )),
            1_u8 => Gate::AnyOf(InputSet(
                self.wire
                    .read_vec(unread, |cur| self.dec_input_num(cur))?
                    .into_boxed_slice(),
            )),
            2_u8 => Gate::Always,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let fails = match self.wire.read_tag(unread)?.0 {
            0_u8 => RowFailure::Never,
            1_u8 => RowFailure::OnRows(InputSet(
                self.wire
                    .read_vec(unread, |cur| self.dec_input_num(cur))?
                    .into_boxed_slice(),
            )),
            2_u8 => RowFailure::UnlessLocated(ColumnNumber::from(self.wire.read_u32(unread)?.0)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let columns = self
            .wire
            .read_vec(unread, |cur| match self.wire.read_tag(cur)?.0 {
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
            .read_vec(unread, |cur| {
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

    /// Write [`BoundSource`].
    fn enc_source(
        &self,
        encoded: &mut WireOwnedBytes,
        src: &BoundSource,
    ) -> Result<(), PackFrameFault> {
        match src {
            BoundSource::Node(id) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*id)));
            }
            BoundSource::Catalog { relation, slot } => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.operators.enc_relation(encoded, *relation)?;
                self.operators.enc_count(encoded, *slot);
            }
            BoundSource::Tree {
                relation,
                slot,
                form,
                columns,
            } => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.operators.enc_relation(encoded, *relation)?;
                self.operators.enc_count(encoded, *slot);
                let form_tag = match form {
                    TreeForm::Edges => 0_u8,
                    TreeForm::Elements => 1_u8,
                    TreeForm::Places => 2_u8,
                    TreeForm::TokenLinks => 3_u8,
                };
                self.wire.write_tag(encoded, WireTag(form_tag));
                self.wire.write_slice(encoded, columns, |buf, &col| {
                    self.wire.write_u32(buf, WireU32(u32::from(col)));
                });
            }
            BoundSource::Other => self.wire.write_tag(encoded, WireTag(3_u8)),
        }
        Ok(())
    }

    /// Read [`BoundSource`].
    fn dec_source(&self, unread: &mut WireBytes<'_>) -> Result<BoundSource, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(BoundSource::Node(PlanNodeId::from(
                self.wire.read_u32(unread)?.0,
            ))),
            1_u8 => Ok(BoundSource::Catalog {
                relation: self.operators.dec_relation(unread)?,
                slot: self.operators.dec_count(unread)?,
            }),
            2_u8 => {
                let relation = self.operators.dec_relation(unread)?;
                let slot = self.operators.dec_count(unread)?;
                let form = match self.wire.read_tag(unread)?.0 {
                    0_u8 => TreeForm::Edges,
                    1_u8 => TreeForm::Elements,
                    2_u8 => TreeForm::Places,
                    3_u8 => TreeForm::TokenLinks,
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                let columns = self
                    .wire
                    .read_vec(unread, |cur| {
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
    fn enc_node(
        &self,
        encoded: &mut WireOwnedBytes,
        node: &BoundNodeSnapshot,
    ) -> Result<(), PackFrameFault> {
        self.wire.write_u32(encoded, WireU32(node.call_id.0));
        self.wire.write_u32(encoded, WireU32(node.shape_id.0));
        self.wire
            .write_slice(encoded, &node.node_inputs, |buf, &id| {
                self.wire.write_u32(buf, WireU32(u32::from(id)));
            });
        self.wire
            .try_write_slice(encoded, &node.node_sources, |buf, item| {
                self.enc_source(buf, item)
            })?;
        self.enc_subject(encoded, node.subject_scope);
        self.enc_summary(encoded, &node.step_summary);
        let cons = match node.consumer_class {
            ConsumersSnapshot::Unused => 0_u8,
            ConsumersSnapshot::Single => 1_u8,
            ConsumersSnapshot::Shared => 2_u8,
        };
        self.wire.write_tag(encoded, WireTag(cons));
        self.operators.enc_count(encoded, node.consumers_total);
        self.wire
            .write_slice(encoded, &node.node_producers, |buf, prod| match *prod {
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
            .write_slice(encoded, &node.input_shapes, |buf, id| {
                self.wire.write_u32(buf, WireU32(id.0));
            });
        match &node.step_binding {
            OptionalPreparedStep::Absent => self.wire.write_tag(encoded, WireTag(0_u8)),
            OptionalPreparedStep::Step(step) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.steps.enc_prepared_step(encoded, step);
            }
        }
        match &node.node_fault {
            OptionalNodeFault::Absent => self.wire.write_tag(encoded, WireTag(0_u8)),
            OptionalNodeFault::Fault(fault) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.operators.enc_fault(encoded, fault);
            }
        }
        self.enc_scope(encoded, node.step_lifetime);
        self.steps.enc_profile(encoded, &node.node_profile);
        self.wire.write_u8(encoded, WireU8(node.node_stop_flags.0));
        match &node.node_stop_deps {
            StopDepsSnapshot::None => self.wire.write_tag(encoded, WireTag(0_u8)),
            StopDepsSnapshot::One(id) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*id)));
            }
            StopDepsSnapshot::AnyTwo(lhs, rhs) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*lhs)));
                self.wire.write_u32(encoded, WireU32(u32::from(*rhs)));
            }
            StopDepsSnapshot::AnyMany(ids) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.wire.write_slice(encoded, ids, |buf, &id| {
                    self.wire.write_u32(buf, WireU32(u32::from(id)));
                });
            }
            StopDepsSnapshot::AllOf(ids) => {
                self.wire.write_tag(encoded, WireTag(4_u8));
                self.wire.write_slice(encoded, ids, |buf, &id| {
                    self.wire.write_u32(buf, WireU32(u32::from(id)));
                });
            }
        }
        Ok(())
    }

    /// Read [`BoundNodeSnapshot`].
    fn dec_node(&self, unread: &mut WireBytes<'_>) -> Result<BoundNodeSnapshot, PackDecodeFault> {
        let call_id = CallPoolId(self.wire.read_u32(unread)?.0);
        let shape_id = ShapePoolId(self.wire.read_u32(unread)?.0);
        let node_inputs = self.wire.read_vec(unread, |cur| {
            Ok(PlanNodeId::from(self.wire.read_u32(cur)?.0))
        })?;
        let node_sources = self.wire.read_vec(unread, |cur| self.dec_source(cur))?;
        let subject_scope = self.dec_subject(unread)?;
        let step_summary = self.dec_summary(unread)?;
        let consumer_class = match self.wire.read_tag(unread)?.0 {
            0_u8 => ConsumersSnapshot::Unused,
            1_u8 => ConsumersSnapshot::Single,
            2_u8 => ConsumersSnapshot::Shared,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let consumers_total = self.operators.dec_count(unread)?;
        let node_producers =
            self.wire
                .read_vec(unread, |cur| match self.wire.read_tag(cur)?.0 {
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
            .read_vec(unread, |cur| Ok(ShapePoolId(self.wire.read_u32(cur)?.0)))?;
        let step_binding = match self.wire.read_tag(unread)?.0 {
            0_u8 => OptionalPreparedStep::Absent,
            1_u8 => OptionalPreparedStep::Step(self.steps.dec_prepared_step(unread)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let node_fault = match self.wire.read_tag(unread)?.0 {
            0_u8 => OptionalNodeFault::Absent,
            1_u8 => OptionalNodeFault::Fault(self.operators.dec_fault(unread)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let step_lifetime = self.dec_scope(unread)?;
        let node_profile = self.steps.dec_profile(unread)?;
        let node_stop_flags = StopFlagsBits(self.wire.read_u8(unread)?.0);
        let node_stop_deps = match self.wire.read_tag(unread)?.0 {
            0_u8 => StopDepsSnapshot::None,
            1_u8 => StopDepsSnapshot::One(PlanNodeId::from(self.wire.read_u32(unread)?.0)),
            2_u8 => StopDepsSnapshot::AnyTwo(
                PlanNodeId::from(self.wire.read_u32(unread)?.0),
                PlanNodeId::from(self.wire.read_u32(unread)?.0),
            ),
            3_u8 => StopDepsSnapshot::AnyMany(self.wire.read_vec(unread, |cur| {
                Ok(PlanNodeId::from(self.wire.read_u32(cur)?.0))
            })?),
            4_u8 => StopDepsSnapshot::AllOf(self.wire.read_vec(unread, |cur| {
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

    fn enc_scope(&self, encoded: &mut WireOwnedBytes, scope: StepScope) {
        let tag = match scope {
            StepScope::CrossFile => 0_u8,
            StepScope::PerFile => 1_u8,
        };
        self.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_scope(&self, unread: &mut WireBytes<'_>) -> Result<StepScope, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(StepScope::CrossFile),
            1_u8 => Ok(StepScope::PerFile),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_subject(&self, encoded: &mut WireOwnedBytes, scope: SubjectScope) {
        match scope {
            SubjectScope::AllRows => self.wire.write_tag(encoded, WireTag(0_u8)),
            SubjectScope::AdmittedBy(col) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(col)));
            }
        }
    }

    fn dec_subject(&self, unread: &mut WireBytes<'_>) -> Result<SubjectScope, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(SubjectScope::AllRows),
            1_u8 => Ok(SubjectScope::AdmittedBy(ColumnNumber::from(
                self.wire.read_u32(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_prepared(
        &self,
        encoded: &mut WireOwnedBytes,
        snap: &PreparedSnapshot,
    ) -> Result<(), PackFrameFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::enc_prepared)).into(),
            || {
                self.operators.enc_shapes(encoded, &snap.shapes);
                self.wire.write_slice(encoded, &snap.regexes, |buf, pat| {
                    self.wire.write_str(buf, WireStr(pat.0.as_str()));
                });
                self.wire.write_slice(encoded, &snap.globs, |buf, glob| {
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
                    .enc_calls(encoded, CallPool::Prepared, &snap.calls);
                self.wire
                    .write_slice(encoded, &snap.symbol_sets, |buf, words| {
                        self.wire.write_slice(buf, &words.0, |inner, word| {
                            self.wire.write_u64(inner, WireU64(word.0));
                        });
                    });
                self.wire.write_len(encoded, WireLen(snap.nodes.len()));
                for node in &snap.nodes {
                    self.enc_node(encoded, node)?;
                }
                self.wire.write_slice(encoded, &snap.demands, |buf, item| {
                    self.enc_demand(buf, item);
                });
                self.wire
                    .write_slice(encoded, &snap.rule_demands, |buf, entry| {
                        self.wire.write_u32(buf, WireU32(u32::from(entry.rule)));
                        self.wire.write_slice(buf, &entry.demands, |buf, item| {
                            self.enc_demand(buf, item);
                        });
                    });
                self.wire.write_slice(encoded, &snap.refused, |buf, fault| {
                    self.wire.write_u32(buf, WireU32(u32::from(fault.rule)));
                    self.operators.enc_fault(buf, &fault.fault);
                });
                let emit_tag = match snap.emission {
                    EmissionModeSnapshot::AdHoc => 0_u8,
                    EmissionModeSnapshot::Declared => 1_u8,
                };
                self.wire.write_tag(encoded, WireTag(emit_tag));
                self.wire
                    .write_slice(encoded, &snap.partition_subgraphs, |buf, sub| {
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
                self.prefixes.enc_prefix(encoded, &snap.prefix);
                Ok(())
            },
        )
    }

    fn dec_prepared(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PreparedSnapshot, PackDecodeFault> {
        let shapes = self
            .wire
            .read_vec(unread, |cur| self.operators.dec_shape(cur))?;
        let regexes = self.wire.read_vec(unread, |cur| {
            Ok(PatternString(self.wire.read_string(cur)?.0))
        })?;
        let globs = self.wire.read_vec(unread, |cur| {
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
        let calls = self.wire.read_vec(unread, |cur| self.calls.dec_call(cur))?;
        let symbol_sets = self.wire.read_vec(unread, |cur| {
            Ok(WordList(self.wire.read_vec(cur, |inner| {
                Ok(SnapshotWord(self.wire.read_u64(inner)?.0))
            })?))
        })?;
        let nodes = self.wire.read_vec(unread, |cur| self.dec_node(cur))?;
        let demands = self.wire.read_vec(unread, |cur| self.dec_demand(cur))?;
        let rule_demands = self.wire.read_vec(unread, |cur| {
            Ok(RuleDemandSnapshot {
                rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                demands: self.wire.read_vec(cur, |cur| self.dec_demand(cur))?,
            })
        })?;
        let refused = self.wire.read_vec(unread, |cur| {
            Ok(RuleFault {
                rule: RuleOrdinal::from(self.wire.read_u32(cur)?.0),
                fault: self.operators.dec_fault(cur)?,
            })
        })?;
        let emission = match self.wire.read_tag(unread)?.0 {
            0_u8 => EmissionModeSnapshot::AdHoc,
            1_u8 => EmissionModeSnapshot::Declared,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let partition_subgraphs = self.wire.read_vec(unread, |cur| {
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
        let prefix = self.prefixes.dec_prefix(unread)?;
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
