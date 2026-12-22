//! Direct binary wire encoding and decoding for [`PreparedSnapshot`].

use super::super::super::types::{CallPool, PackDecodeFault};
use super::super::super::types::{
    PreparedInstructions, PreparedPlanFormat, PreparedPlanPools, PreparedWireFormat,
};
use super::super::call_codec::interface::CallCodecServicePort;
use super::super::operator_codec::interface::OperatorCodecServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireLen, WireOwnedBytes, WireStr, WireTag, WireU8, WireU32, WireU64,
};
use super::super::prefix_codec::interface::PrefixCodecServicePort;
use super::super::step_codec::interface::StepCodecServicePort;
use super::interface::PreparedCodecServicePort;
use crate::domain::pack_cache::types::PackFrameFault;
use instrumentation::Instruments;
use ryo_operators::prepare::types::{
    BoundObservationPlace, BoundSource, ColumnOrigin, ColumnSet, Demand, FrontierPlace, Gate,
    HostedNumber, InputDemand, InputNumber, InputSet, ObservationBindingId, RowFailure, RuleFault,
    RuleOrdinal, StepScope, StepSummary, StepTest, SubjectScope, TreeForm,
};
use ryo_operators::snapshot::schema::SnapshotWord;
use ryo_operators::snapshot::types::{
    BoundNodeSnapshot, CallPoolId, ConsumersSnapshot, EmissionModeSnapshot, GlobByteOffset,
    GlobPoolEntry, InterpretedGlobSnapshot, OptionalNodeFault, OptionalPreparedStep,
    PartitionSubgraphSnapshot, PatternString, PreparedSnapshot, ProducerSnapshot,
    RuleDemandSnapshot, ShapePoolId, StopDepsSnapshot, StopFlagsBits, WordList,
};
use ryo_operators::steps::types::{PlanNodeId, RelationInput, SourceOrdinal};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;

/// Write a discriminant tag via the bound wire codec.
macro_rules! put_tag {
    ($self:expr, $encoded:expr, $tag:expr) => {
        $self.wire().write_tag($encoded, WireTag($tag))
    };
}

/// Read a discriminant tag via the bound wire codec.
macro_rules! get_tag {
    ($self:expr, $unread:expr) => {
        $self.wire().read_tag($unread)?.0
    };
}

/// Write a `u32` field via the bound wire codec.
macro_rules! put_u32 {
    ($self:expr, $encoded:expr, $value:expr) => {
        $self.wire().write_u32($encoded, WireU32($value))
    };
}

/// Read a `u32` field via the bound wire codec.
macro_rules! get_u32 {
    ($self:expr, $unread:expr) => {
        $self.wire().read_u32($unread)?.0
    };
}

/// Write a collection length prefix via the bound wire codec.
macro_rules! put_len {
    ($self:expr, $encoded:expr, $len:expr) => {
        $self.wire().write_len($encoded, WireLen($len))
    };
}

/// Read a length-prefixed vector using a bounded header capacity.
macro_rules! read_vec {
    ($self:expr, $unread:expr, $elem:expr) => {{
        let header = $self.wire().read_vec_header($unread)?;
        let mut out = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            out.push($elem);
        }
        out
    }};
}

/// Codecs used together for a prepared snapshot.
type BoundPreparedFormat<W, O, L, S, P> =
    PreparedPlanFormat<PreparedWireFormat<W, O>, PreparedPlanPools<PreparedInstructions<L, S>, P>>;

/// [`PreparedCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct PreparedCodecService<I, PreparedPlanFormat> {
    /// Recorder supplied by the composition root.
    instruments: I,
    /// Plan format.
    format: PreparedPlanFormat,
}
impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    L: CallCodecServicePort<Instruments = I>,
    S: StepCodecServicePort<Instruments = I>,
    P: PrefixCodecServicePort<Instruments = I>,
    I: Instruments,
> PreparedCodecService<I, BoundPreparedFormat<W, O, L, S, P>>
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(format: BoundPreparedFormat<W, O, L, S, P>, instruments: I) -> Self {
        Self {
            instruments,
            format,
        }
    }
    /// Binary primitives shared by the plan pools.
    const fn wire(&self) -> &W {
        &self.format.encoding.wire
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

    /// Write [`InputNumber`].
    fn enc_input_num(&self, encoded: &mut WireOwnedBytes, num: InputNumber) {
        let raw = u64::try_from(usize::from(num)).unwrap_or(u64::MAX);
        self.wire().write_u64(encoded, WireU64(raw));
    }

    /// Read [`InputNumber`].
    fn dec_input_num(&self, unread: &mut WireBytes<'_>) -> Result<InputNumber, PackDecodeFault> {
        let raw = self.wire().read_u64(unread)?.0;
        usize::try_from(raw)
            .map(InputNumber::from)
            .map_err(|_err| PackDecodeFault::InvalidDomain)
    }

    /// Write an [`InputSet`].
    fn enc_input_set(&self, encoded: &mut WireOwnedBytes, set: &InputSet) {
        put_len!(self, encoded, set.0.len());
        for &num in &set.0 {
            self.enc_input_num(encoded, num);
        }
    }

    /// Read an [`InputSet`].
    fn dec_input_set(&self, unread: &mut WireBytes<'_>) -> Result<InputSet, PackDecodeFault> {
        Ok(InputSet(
            read_vec!(self, unread, self.dec_input_num(unread)?).into_boxed_slice(),
        ))
    }

    /// Write a slice of [`PatternString`]s.
    fn enc_patterns(&self, encoded: &mut WireOwnedBytes, patterns: &[PatternString]) {
        put_len!(self, encoded, patterns.len());
        for pat in patterns {
            self.wire().write_str(encoded, WireStr(pat.0.as_str()));
        }
    }

    /// Read a vector of [`PatternString`]s.
    fn dec_patterns(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<Vec<PatternString>, PackDecodeFault> {
        Ok(read_vec!(
            self,
            unread,
            PatternString(self.wire().read_string(unread)?.0)
        ))
    }

    /// Write a slice of [`InputDemand`]s.
    fn enc_demands(&self, encoded: &mut WireOwnedBytes, items: &[InputDemand]) {
        put_len!(self, encoded, items.len());
        for item in items {
            self.enc_demand(encoded, item);
        }
    }

    /// Read a vector of [`InputDemand`]s.
    fn dec_demands(&self, unread: &mut WireBytes<'_>) -> Result<Vec<InputDemand>, PackDecodeFault> {
        let header = self.wire().read_vec_header(unread)?;
        let mut items = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            items.push(self.dec_demand(unread)?);
        }
        Ok(items)
    }

    /// Write [`InputDemand`].
    fn enc_demand(&self, encoded: &mut WireOwnedBytes, demand: &InputDemand) {
        put_u32!(self, encoded, u32::from(demand.input));
        match &demand.demand {
            Demand::Columns(set) => {
                put_tag!(self, encoded, 0_u8);
                self.put_u32s(encoded, &set.0);
            }
            Demand::Exists => put_tag!(self, encoded, 1_u8),
            Demand::Key { column, key } => {
                put_tag!(self, encoded, 2_u8);
                put_u32!(self, encoded, u32::from(*column));
                self.wire().write_u64(encoded, WireU64(u64::from(*key)));
            }
        }
    }

    /// Read [`InputDemand`].
    fn dec_demand(&self, unread: &mut WireBytes<'_>) -> Result<InputDemand, PackDecodeFault> {
        let input = RelationInput::from(get_u32!(self, unread));
        let demand = match get_tag!(self, unread) {
            0_u8 => Demand::Columns(ColumnSet(self.get_u32s(unread)?.into_boxed_slice())),
            1_u8 => Demand::Exists,
            2_u8 => Demand::Key {
                column: ColumnNumber::from(get_u32!(self, unread)),
                key: CellWord::from(self.wire().read_u64(unread)?.0),
            },
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(InputDemand { input, demand })
    }

    /// Write [`StepSummary`].
    fn enc_summary(&self, encoded: &mut WireOwnedBytes, summary: &StepSummary) {
        let operators = &self.format.encoding.operators;
        match &summary.gate {
            Gate::AllOf(set) => {
                put_tag!(self, encoded, 0_u8);
                self.enc_input_set(encoded, set);
            }
            Gate::AnyOf(set) => {
                put_tag!(self, encoded, 1_u8);
                self.enc_input_set(encoded, set);
            }
            Gate::Always => put_tag!(self, encoded, 2_u8),
        }
        match &summary.fails {
            RowFailure::Never => put_tag!(self, encoded, 0_u8),
            RowFailure::OnRows(set) => {
                put_tag!(self, encoded, 1_u8);
                self.enc_input_set(encoded, set);
            }
            RowFailure::UnlessLocated(col) => {
                put_tag!(self, encoded, 2_u8);
                put_u32!(self, encoded, u32::from(*col));
            }
        }
        put_len!(self, encoded, summary.columns.len());
        for &origin in &summary.columns {
            match origin {
                ColumnOrigin::Input { input, column } => {
                    put_tag!(self, encoded, 0_u8);
                    self.enc_input_num(encoded, input);
                    put_u32!(self, encoded, u32::from(column));
                }
                ColumnOrigin::Made => put_tag!(self, encoded, 1_u8),
            }
        }
        put_len!(self, encoded, summary.tests.len());
        for test in &summary.tests {
            self.enc_input_num(encoded, test.input);
            put_u32!(self, encoded, u32::from(test.column));
            operators.enc_function(encoded, test.function);
            self.put_u32s(encoded, &test.literals);
        }
    }

    /// Read [`StepSummary`].
    fn dec_summary(&self, unread: &mut WireBytes<'_>) -> Result<StepSummary, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let gate = match get_tag!(self, unread) {
            0_u8 => Gate::AllOf(self.dec_input_set(unread)?),
            1_u8 => Gate::AnyOf(self.dec_input_set(unread)?),
            2_u8 => Gate::Always,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let fails = match get_tag!(self, unread) {
            0_u8 => RowFailure::Never,
            1_u8 => RowFailure::OnRows(self.dec_input_set(unread)?),
            2_u8 => RowFailure::UnlessLocated(ColumnNumber::from(get_u32!(self, unread))),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let col_header = self.wire().read_vec_header(unread)?;
        let mut columns = Vec::with_capacity(col_header.prealloc.0);
        for _ in 0..col_header.count.0 {
            columns.push(match get_tag!(self, unread) {
                0_u8 => ColumnOrigin::Input {
                    input: self.dec_input_num(unread)?,
                    column: ColumnNumber::from(get_u32!(self, unread)),
                },
                1_u8 => ColumnOrigin::Made,
                _ => return Err(PackDecodeFault::InvalidPayload),
            });
        }
        let test_header = self.wire().read_vec_header(unread)?;
        let mut tests = Vec::with_capacity(test_header.prealloc.0);
        for _ in 0..test_header.count.0 {
            let input = self.dec_input_num(unread)?;
            let column = ColumnNumber::from(get_u32!(self, unread));
            let function = operators.dec_function(unread)?;
            let literals: Vec<TextId> = self.get_u32s(unread)?;
            tests.push(StepTest {
                input,
                column,
                function,
                literals: literals.into_boxed_slice(),
            });
        }
        Ok(StepSummary {
            gate,
            fails,
            columns: columns.into_boxed_slice(),
            tests: tests.into_boxed_slice(),
        })
    }

    /// Write [`BoundSource`].
    fn enc_source(
        &self,
        encoded: &mut WireOwnedBytes,
        src: &BoundSource,
    ) -> Result<(), PackFrameFault> {
        let operators = &self.format.encoding.operators;
        match src {
            BoundSource::Node(id) => {
                put_tag!(self, encoded, 0_u8);
                put_u32!(self, encoded, u32::from(*id));
            }
            BoundSource::Catalog { relation, slot } => {
                put_tag!(self, encoded, 1_u8);
                operators.enc_relation(encoded, *relation)?;
                operators.enc_count(encoded, *slot);
            }
            BoundSource::Tree {
                relation,
                slot,
                form,
                columns,
            } => {
                put_tag!(self, encoded, 2_u8);
                operators.enc_relation(encoded, *relation)?;
                operators.enc_count(encoded, *slot);
                let form_tag = match form {
                    TreeForm::Edges => 0_u8,
                    TreeForm::Elements => 1_u8,
                    TreeForm::Places => 2_u8,
                    TreeForm::TokenLinks => 3_u8,
                };
                put_tag!(self, encoded, form_tag);
                self.put_u32s(encoded, columns);
            }
            BoundSource::Other => put_tag!(self, encoded, 3_u8),
        }
        Ok(())
    }

    /// Read [`BoundSource`].
    fn dec_source(&self, unread: &mut WireBytes<'_>) -> Result<BoundSource, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        match get_tag!(self, unread) {
            0_u8 => Ok(BoundSource::Node(PlanNodeId::from(get_u32!(self, unread)))),
            1_u8 => Ok(BoundSource::Catalog {
                relation: operators.dec_relation(unread)?,
                slot: operators.dec_count(unread)?,
            }),
            2_u8 => {
                let relation = operators.dec_relation(unread)?;
                let slot = operators.dec_count(unread)?;
                let form = match get_tag!(self, unread) {
                    0_u8 => TreeForm::Edges,
                    1_u8 => TreeForm::Elements,
                    2_u8 => TreeForm::Places,
                    3_u8 => TreeForm::TokenLinks,
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                Ok(BoundSource::Tree {
                    relation,
                    slot,
                    form,
                    columns: self.get_u32s(unread)?.into_boxed_slice(),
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
        let operators = &self.format.encoding.operators;
        let steps = &self.format.pools.instructions.steps;
        put_u32!(self, encoded, node.call_id.0);
        put_u32!(self, encoded, node.shape_id.0);
        self.put_u32s(encoded, &node.node_inputs);
        put_len!(self, encoded, node.node_sources.len());
        for item in &node.node_sources {
            self.enc_source(encoded, item)?;
        }
        self.enc_subject(encoded, node.subject_scope);
        self.enc_summary(encoded, &node.step_summary);
        let cons = match node.consumer_class {
            ConsumersSnapshot::Unused => 0_u8,
            ConsumersSnapshot::Single => 1_u8,
            ConsumersSnapshot::Shared => 2_u8,
        };
        put_tag!(self, encoded, cons);
        operators.enc_count(encoded, node.consumers_total);
        put_len!(self, encoded, node.node_producers.len());
        for &prod in &node.node_producers {
            match prod {
                ProducerSnapshot::Node(id) => {
                    put_tag!(self, encoded, 0_u8);
                    put_u32!(self, encoded, u32::from(id));
                }
                ProducerSnapshot::Relation(rel) => {
                    put_tag!(self, encoded, 1_u8);
                    put_u32!(self, encoded, u32::from(rel));
                }
                ProducerSnapshot::Frontier(frontier) => {
                    put_tag!(self, encoded, 2_u8);
                    put_u32!(self, encoded, u32::from(frontier.rule));
                    self.enc_input_num(encoded, frontier.input);
                }
                ProducerSnapshot::Hosted(host) => {
                    put_tag!(self, encoded, 3_u8);
                    put_u32!(self, encoded, u32::from(host));
                }
                ProducerSnapshot::Supplied(input) => {
                    put_tag!(self, encoded, 4_u8);
                    self.enc_input_num(encoded, input);
                }
                ProducerSnapshot::Observation(obs) => {
                    put_tag!(self, encoded, 5_u8);
                    put_u32!(self, encoded, u32::from(obs.rule));
                    put_u32!(self, encoded, u32::from(obs.input));
                }
            }
        }
        put_len!(self, encoded, node.input_shapes.len());
        for id in &node.input_shapes {
            put_u32!(self, encoded, id.0);
        }
        match &node.step_binding {
            OptionalPreparedStep::Absent => put_tag!(self, encoded, 0_u8),
            OptionalPreparedStep::Step(step) => {
                put_tag!(self, encoded, 1_u8);
                steps.enc_prepared_step(encoded, step);
            }
        }
        match &node.node_fault {
            OptionalNodeFault::Absent => put_tag!(self, encoded, 0_u8),
            OptionalNodeFault::Fault(fault) => {
                put_tag!(self, encoded, 1_u8);
                operators.enc_fault(encoded, fault);
            }
        }
        self.enc_scope(encoded, node.step_lifetime);
        steps.enc_profile(encoded, &node.node_profile);
        self.wire()
            .write_u8(encoded, WireU8(node.node_stop_flags.0));
        match &node.node_stop_deps {
            StopDepsSnapshot::None => put_tag!(self, encoded, 0_u8),
            StopDepsSnapshot::One(id) => {
                put_tag!(self, encoded, 1_u8);
                put_u32!(self, encoded, u32::from(*id));
            }
            StopDepsSnapshot::AnyTwo(lhs, rhs) => {
                put_tag!(self, encoded, 2_u8);
                put_u32!(self, encoded, u32::from(*lhs));
                put_u32!(self, encoded, u32::from(*rhs));
            }
            StopDepsSnapshot::AnyMany(ids) => {
                put_tag!(self, encoded, 3_u8);
                self.put_u32s(encoded, ids);
            }
            StopDepsSnapshot::AllOf(ids) => {
                put_tag!(self, encoded, 4_u8);
                self.put_u32s(encoded, ids);
            }
        }
        Ok(())
    }

    /// Read [`BoundNodeSnapshot`].
    fn dec_node(&self, unread: &mut WireBytes<'_>) -> Result<BoundNodeSnapshot, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let steps = &self.format.pools.instructions.steps;
        let call_id = CallPoolId(get_u32!(self, unread));
        let shape_id = ShapePoolId(get_u32!(self, unread));
        let node_inputs = self.get_u32s(unread)?;
        let src_header = self.wire().read_vec_header(unread)?;
        let mut node_sources = Vec::with_capacity(src_header.prealloc.0);
        for _ in 0..src_header.count.0 {
            node_sources.push(self.dec_source(unread)?);
        }
        let subject_scope = self.dec_subject(unread)?;
        let step_summary = self.dec_summary(unread)?;
        let consumer_class = match get_tag!(self, unread) {
            0_u8 => ConsumersSnapshot::Unused,
            1_u8 => ConsumersSnapshot::Single,
            2_u8 => ConsumersSnapshot::Shared,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let consumers_total = operators.dec_count(unread)?;
        let prod_header = self.wire().read_vec_header(unread)?;
        let mut node_producers = Vec::with_capacity(prod_header.prealloc.0);
        for _ in 0..prod_header.count.0 {
            node_producers.push(match get_tag!(self, unread) {
                0_u8 => ProducerSnapshot::Node(PlanNodeId::from(get_u32!(self, unread))),
                1_u8 => ProducerSnapshot::Relation(RelationInput::from(get_u32!(self, unread))),
                2_u8 => ProducerSnapshot::Frontier(FrontierPlace {
                    rule: RuleOrdinal::from(get_u32!(self, unread)),
                    input: self.dec_input_num(unread)?,
                }),
                3_u8 => ProducerSnapshot::Hosted(HostedNumber::from(get_u32!(self, unread))),
                4_u8 => ProducerSnapshot::Supplied(self.dec_input_num(unread)?),
                5_u8 => ProducerSnapshot::Observation(BoundObservationPlace {
                    rule: RuleOrdinal::from(get_u32!(self, unread)),
                    input: ObservationBindingId::from(get_u32!(self, unread)),
                }),
                _ => return Err(PackDecodeFault::InvalidPayload),
            });
        }
        let shape_header = self.wire().read_vec_header(unread)?;
        let mut input_shapes = Vec::with_capacity(shape_header.prealloc.0);
        for _ in 0..shape_header.count.0 {
            input_shapes.push(ShapePoolId(get_u32!(self, unread)));
        }
        let step_binding = match get_tag!(self, unread) {
            0_u8 => OptionalPreparedStep::Absent,
            1_u8 => OptionalPreparedStep::Step(steps.dec_prepared_step(unread)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let node_fault = match get_tag!(self, unread) {
            0_u8 => OptionalNodeFault::Absent,
            1_u8 => OptionalNodeFault::Fault(operators.dec_fault(unread)?),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let step_lifetime = self.dec_scope(unread)?;
        let node_profile = steps.dec_profile(unread)?;
        let node_stop_flags = StopFlagsBits(self.wire().read_u8(unread)?.0);
        let node_stop_deps = match get_tag!(self, unread) {
            0_u8 => StopDepsSnapshot::None,
            1_u8 => StopDepsSnapshot::One(PlanNodeId::from(get_u32!(self, unread))),
            2_u8 => StopDepsSnapshot::AnyTwo(
                PlanNodeId::from(get_u32!(self, unread)),
                PlanNodeId::from(get_u32!(self, unread)),
            ),
            3_u8 => StopDepsSnapshot::AnyMany(self.get_u32s(unread)?),
            4_u8 => StopDepsSnapshot::AllOf(self.get_u32s(unread)?),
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
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    L: CallCodecServicePort<Instruments = I>,
    S: StepCodecServicePort<Instruments = I>,
    P: PrefixCodecServicePort<Instruments = I>,
    I: Instruments,
> PreparedCodecServicePort for PreparedCodecService<I, BoundPreparedFormat<W, O, L, S, P>>
{
    type Instruments = I;

    fn enc_scope(&self, encoded: &mut WireOwnedBytes, scope: StepScope) {
        let tag = match scope {
            StepScope::CrossFile => 0_u8,
            StepScope::PerFile => 1_u8,
        };
        put_tag!(self, encoded, tag);
    }

    fn dec_scope(&self, unread: &mut WireBytes<'_>) -> Result<StepScope, PackDecodeFault> {
        match get_tag!(self, unread) {
            0_u8 => Ok(StepScope::CrossFile),
            1_u8 => Ok(StepScope::PerFile),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_subject(&self, encoded: &mut WireOwnedBytes, scope: SubjectScope) {
        match scope {
            SubjectScope::AllRows => put_tag!(self, encoded, 0_u8),
            SubjectScope::AdmittedBy(col) => {
                put_tag!(self, encoded, 1_u8);
                put_u32!(self, encoded, u32::from(col));
            }
        }
    }

    fn dec_subject(&self, unread: &mut WireBytes<'_>) -> Result<SubjectScope, PackDecodeFault> {
        match get_tag!(self, unread) {
            0_u8 => Ok(SubjectScope::AllRows),
            1_u8 => Ok(SubjectScope::AdmittedBy(ColumnNumber::from(get_u32!(
                self, unread
            )))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_prepared(
        &self,
        encoded: &mut WireOwnedBytes,
        snap: &PreparedSnapshot,
    ) -> Result<(), PackFrameFault> {
        let operators = &self.format.encoding.operators;
        let calls = &self.format.pools.instructions.calls;
        let prefixes = &self.format.pools.prefixes;
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::enc_prepared)).into(),
            || {
                operators.enc_shapes(encoded, &snap.shapes);
                self.enc_patterns(encoded, &snap.regexes);
                put_len!(self, encoded, snap.globs.len());
                for glob in &snap.globs {
                    self.enc_patterns(encoded, &glob.compiled_patterns);
                    put_len!(self, encoded, glob.interpreted.len());
                    for item in &glob.interpreted {
                        self.wire()
                            .write_str(encoded, WireStr(item.glob_pattern.0.as_str()));
                        put_u32!(self, encoded, item.required_start.0);
                        put_u32!(self, encoded, item.required_end.0);
                    }
                }
                calls.enc_calls(encoded, CallPool::Prepared, &snap.calls);
                put_len!(self, encoded, snap.symbol_sets.len());
                for words in &snap.symbol_sets {
                    put_len!(self, encoded, words.0.len());
                    for word in &words.0 {
                        self.wire().write_u64(encoded, WireU64(word.0));
                    }
                }
                put_len!(self, encoded, snap.nodes.len());
                for node in &snap.nodes {
                    self.enc_node(encoded, node)?;
                }
                self.enc_demands(encoded, &snap.demands);
                put_len!(self, encoded, snap.rule_demands.len());
                for entry in &snap.rule_demands {
                    put_u32!(self, encoded, u32::from(entry.rule));
                    self.enc_demands(encoded, &entry.demands);
                }
                put_len!(self, encoded, snap.refused.len());
                for fault in &snap.refused {
                    put_u32!(self, encoded, u32::from(fault.rule));
                    operators.enc_fault(encoded, &fault.fault);
                }
                let emit_tag = match snap.emission {
                    EmissionModeSnapshot::AdHoc => 0_u8,
                    EmissionModeSnapshot::Declared => 1_u8,
                };
                put_tag!(self, encoded, emit_tag);
                put_len!(self, encoded, snap.partition_subgraphs.len());
                for sub in &snap.partition_subgraphs {
                    put_u32!(self, encoded, u32::from(sub.target_node));
                    put_u32!(self, encoded, u32::from(sub.target_column));
                    put_u32!(self, encoded, u32::from(sub.entry_id));
                    let raw = u64::try_from(usize::from(sub.keyed_source)).unwrap_or(u64::MAX);
                    self.wire().write_u64(encoded, WireU64(raw));
                    put_u32!(self, encoded, u32::from(sub.keyed_col));
                    self.put_u32s(encoded, &sub.external_nodes);
                    self.put_u32s(encoded, &sub.subgraph_nodes);
                }
                prefixes.enc_prefix(encoded, &snap.prefix);
                Ok(())
            },
        )
    }

    fn dec_prepared(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PreparedSnapshot, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let prefixes = &self.format.pools.prefixes;
        let shapes = read_vec!(self, unread, operators.dec_shape(unread)?);
        let regexes = self.dec_patterns(unread)?;
        let globs = read_vec!(
            self,
            unread,
            GlobPoolEntry {
                compiled_patterns: self.dec_patterns(unread)?,
                interpreted: read_vec!(
                    self,
                    unread,
                    InterpretedGlobSnapshot {
                        glob_pattern: PatternString(self.wire().read_string(unread)?.0),
                        required_start: GlobByteOffset(get_u32!(self, unread)),
                        required_end: GlobByteOffset(get_u32!(self, unread)),
                    }
                ),
            }
        );
        let calls = read_vec!(
            self,
            unread,
            self.format.pools.instructions.calls.dec_call(unread)?
        );
        let symbol_sets = read_vec!(
            self,
            unread,
            WordList(read_vec!(
                self,
                unread,
                SnapshotWord(self.wire().read_u64(unread)?.0)
            ))
        );
        let nodes = read_vec!(self, unread, self.dec_node(unread)?);
        let demands = self.dec_demands(unread)?;
        let rule_demands = read_vec!(
            self,
            unread,
            RuleDemandSnapshot {
                rule: RuleOrdinal::from(get_u32!(self, unread)),
                demands: self.dec_demands(unread)?,
            }
        );
        let refused = read_vec!(
            self,
            unread,
            RuleFault {
                rule: RuleOrdinal::from(get_u32!(self, unread)),
                fault: operators.dec_fault(unread)?,
            }
        );
        let emission = match get_tag!(self, unread) {
            0_u8 => EmissionModeSnapshot::AdHoc,
            1_u8 => EmissionModeSnapshot::Declared,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let partition_subgraphs = read_vec!(self, unread, {
            let target_node = PlanNodeId::from(get_u32!(self, unread));
            let target_column = ColumnNumber::from(get_u32!(self, unread));
            let entry_id = PlanNodeId::from(get_u32!(self, unread));
            let raw_src = self.wire().read_u64(unread)?.0;
            let keyed_source = SourceOrdinal::from(
                usize::try_from(raw_src).map_err(|_err| PackDecodeFault::InvalidDomain)?,
            );
            let keyed_col = ColumnNumber::from(get_u32!(self, unread));
            PartitionSubgraphSnapshot {
                target_node,
                target_column,
                entry_id,
                keyed_source,
                keyed_col,
                external_nodes: self.get_u32s(unread)?,
                subgraph_nodes: self.get_u32s(unread)?,
            }
        });
        let prefix = prefixes.dec_prefix(unread)?;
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
