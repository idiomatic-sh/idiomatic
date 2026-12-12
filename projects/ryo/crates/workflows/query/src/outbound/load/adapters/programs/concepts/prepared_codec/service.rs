//! Direct binary wire encoding and decoding for [`PreparedSnapshot`].

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
use super::super::call_codec::service::{CallEncoder, dec_call};
use super::super::operator_codec::service::ShapeEncoder;
use super::super::operator_codec::service::{
    dec_count, dec_fault, dec_function, dec_relation, dec_shape, enc_count, enc_fault,
    enc_function, enc_relation,
};
use super::super::pack_wire::service::{
    read_string, read_tag, read_u8, read_u16, read_u32, read_u64, read_vec, write_len, write_slice,
    write_str, write_tag, write_u8, write_u16, write_u32, write_u64,
};
use super::super::pack_wire::types::{
    WireLen, WireReader, WireStr, WireTag, WireU8, WireU16, WireU32, WireU64, WireWriter,
};
use super::super::prefix_codec::service::PrefixEncoder;
use super::super::prefix_codec::service::dec_prefix;
use super::super::step_codec::service::StepEncoder;
use super::super::step_codec::service::dec_prepared_step;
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

/// Write [`StepScope`].
pub(crate) fn enc_scope(writer: &mut WireWriter, scope: StepScope) {
    let tag = match scope {
        StepScope::CrossFile => 0_u8,
        StepScope::PerFile => 1_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read [`StepScope`].
pub(crate) fn dec_scope(reader: &mut WireReader<'_>) -> Result<StepScope, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(StepScope::CrossFile),
        1_u8 => Ok(StepScope::PerFile),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`SubjectScope`].
pub(crate) fn enc_subject(writer: &mut WireWriter, scope: SubjectScope) {
    match scope {
        SubjectScope::AllRows => write_tag(writer, WireTag(0_u8)),
        SubjectScope::AdmittedBy(col) => {
            write_tag(writer, WireTag(1_u8));
            write_u32(writer, WireU32(u32::from(col)));
        }
    }
}

/// Read [`SubjectScope`].
pub(crate) fn dec_subject(reader: &mut WireReader<'_>) -> Result<SubjectScope, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(SubjectScope::AllRows),
        1_u8 => Ok(SubjectScope::AdmittedBy(ColumnNumber::from(
            read_u32(reader)?.0,
        ))),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`InputNumber`].
fn enc_input_num(writer: &mut WireWriter, num: InputNumber) {
    write_u64(
        writer,
        WireU64(u64::try_from(usize::from(num)).unwrap_or(u64::MAX)),
    );
}

/// Read [`InputNumber`].
fn dec_input_num(reader: &mut WireReader<'_>) -> Result<InputNumber, PackDecodeFault> {
    let raw = read_u64(reader)?.0;
    usize::try_from(raw)
        .map(InputNumber::from)
        .map_err(|_err| PackDecodeFault::InvalidDomain)
}

/// Write [`InputDemand`].
fn enc_demand(writer: &mut WireWriter, demand: &InputDemand) {
    write_u32(writer, WireU32(u32::from(demand.input)));
    match &demand.demand {
        Demand::Columns(set) => {
            write_tag(writer, WireTag(0_u8));
            write_slice(writer, &set.0, |buf, &col| {
                write_u32(buf, WireU32(u32::from(col)));
            });
        }
        Demand::Exists => write_tag(writer, WireTag(1_u8)),
        Demand::Key { column, key } => {
            write_tag(writer, WireTag(2_u8));
            write_u32(writer, WireU32(u32::from(*column)));
            write_u64(writer, WireU64(u64::from(*key)));
        }
    }
}

/// Read [`InputDemand`].
fn dec_demand(reader: &mut WireReader<'_>) -> Result<InputDemand, PackDecodeFault> {
    let input = RelationInput::from(read_u32(reader)?.0);
    let demand = match read_tag(reader)?.0 {
        0_u8 => Demand::Columns(ColumnSet(
            read_vec(reader, |cur| Ok(ColumnNumber::from(read_u32(cur)?.0)))?.into_boxed_slice(),
        )),
        1_u8 => Demand::Exists,
        2_u8 => Demand::Key {
            column: ColumnNumber::from(read_u32(reader)?.0),
            key: CellWord::from(read_u64(reader)?.0),
        },
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    Ok(InputDemand { input, demand })
}

/// Write [`StepSummary`].
fn enc_summary(writer: &mut WireWriter, summary: &StepSummary) {
    match &summary.gate {
        Gate::AllOf(set) => {
            write_tag(writer, WireTag(0_u8));
            write_slice(writer, &set.0, |buf, &num| enc_input_num(buf, num));
        }
        Gate::AnyOf(set) => {
            write_tag(writer, WireTag(1_u8));
            write_slice(writer, &set.0, |buf, &num| enc_input_num(buf, num));
        }
        Gate::Always => write_tag(writer, WireTag(2_u8)),
    }
    match &summary.fails {
        RowFailure::Never => write_tag(writer, WireTag(0_u8)),
        RowFailure::OnRows(set) => {
            write_tag(writer, WireTag(1_u8));
            write_slice(writer, &set.0, |buf, &num| enc_input_num(buf, num));
        }
        RowFailure::UnlessLocated(col) => {
            write_tag(writer, WireTag(2_u8));
            write_u32(writer, WireU32(u32::from(*col)));
        }
    }
    write_slice(writer, &summary.columns, |buf, origin| match *origin {
        ColumnOrigin::Input { input, column } => {
            write_tag(buf, WireTag(0_u8));
            enc_input_num(buf, input);
            write_u32(buf, WireU32(u32::from(column)));
        }
        ColumnOrigin::Made => write_tag(buf, WireTag(1_u8)),
    });
    write_slice(writer, &summary.tests, |buf, test| {
        enc_input_num(buf, test.input);
        write_u32(buf, WireU32(u32::from(test.column)));
        enc_function(buf, test.function);
        write_slice(buf, &test.literals, |inner, &id| {
            write_u32(inner, WireU32(u32::from(id)));
        });
    });
}

/// Read [`StepSummary`].
fn dec_summary(reader: &mut WireReader<'_>) -> Result<StepSummary, PackDecodeFault> {
    let gate = match read_tag(reader)?.0 {
        0_u8 => Gate::AllOf(InputSet(
            read_vec(reader, dec_input_num)?.into_boxed_slice(),
        )),
        1_u8 => Gate::AnyOf(InputSet(
            read_vec(reader, dec_input_num)?.into_boxed_slice(),
        )),
        2_u8 => Gate::Always,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let fails = match read_tag(reader)?.0 {
        0_u8 => RowFailure::Never,
        1_u8 => RowFailure::OnRows(InputSet(
            read_vec(reader, dec_input_num)?.into_boxed_slice(),
        )),
        2_u8 => RowFailure::UnlessLocated(ColumnNumber::from(read_u32(reader)?.0)),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let columns = read_vec(reader, |cur| match read_tag(cur)?.0 {
        0_u8 => Ok(ColumnOrigin::Input {
            input: dec_input_num(cur)?,
            column: ColumnNumber::from(read_u32(cur)?.0),
        }),
        1_u8 => Ok(ColumnOrigin::Made),
        _ => Err(PackDecodeFault::InvalidPayload),
    })?
    .into_boxed_slice();
    let tests = read_vec(reader, |cur| {
        Ok(StepTest {
            input: dec_input_num(cur)?,
            column: ColumnNumber::from(read_u32(cur)?.0),
            function: dec_function(cur)?,
            literals: read_vec(cur, |inner| Ok(TextId::from(read_u32(inner)?.0)))?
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
fn enc_profile(writer: &mut WireWriter, profile: &NodeProfileSnapshot) {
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
    write_u8(writer, WireU8(flags));
    write_u16(writer, WireU16(profile.subgraph_weight.0));
    let mult = match profile.multiplicity_blind {
        MultiplicityBlindnessSnapshot::Observing => 0_u8,
        MultiplicityBlindnessSnapshot::BlindDirectDedup => 1_u8,
        MultiplicityBlindnessSnapshot::Blind => 2_u8,
    };
    write_tag(writer, WireTag(mult));
    write_u64(writer, WireU64(profile.relation_deps_mask.0));
}

/// Read [`NodeProfileSnapshot`].
fn dec_profile(reader: &mut WireReader<'_>) -> Result<NodeProfileSnapshot, PackDecodeFault> {
    let flags = read_u8(reader)?.0;
    if (flags & !PROFILE_FLAGS_MASK) != 0_u8 {
        return Err(PackDecodeFault::InvalidDomain);
    }
    let subgraph_weight = SubgraphWeightValue(read_u16(reader)?.0);
    let multiplicity_blind = match read_tag(reader)?.0 {
        0_u8 => MultiplicityBlindnessSnapshot::Observing,
        1_u8 => MultiplicityBlindnessSnapshot::BlindDirectDedup,
        2_u8 => MultiplicityBlindnessSnapshot::Blind,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let relation_deps_mask = RelationDepsMask(read_u64(reader)?.0);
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
fn enc_source(writer: &mut WireWriter, src: &BoundSource) {
    match src {
        BoundSource::Node(id) => {
            write_tag(writer, WireTag(0_u8));
            write_u32(writer, WireU32(u32::from(*id)));
        }
        BoundSource::Catalog { relation, slot } => {
            write_tag(writer, WireTag(1_u8));
            enc_relation(writer, *relation);
            enc_count(writer, *slot);
        }
        BoundSource::Tree {
            relation,
            slot,
            form,
            columns,
        } => {
            write_tag(writer, WireTag(2_u8));
            enc_relation(writer, *relation);
            enc_count(writer, *slot);
            let form_tag = match form {
                TreeForm::Edges => 0_u8,
                TreeForm::Elements => 1_u8,
                TreeForm::Places => 2_u8,
                TreeForm::TokenLinks => 3_u8,
            };
            write_tag(writer, WireTag(form_tag));
            write_slice(writer, columns, |buf, &col| {
                write_u32(buf, WireU32(u32::from(col)));
            });
        }
        BoundSource::Other => write_tag(writer, WireTag(3_u8)),
    }
}

/// Read [`BoundSource`].
fn dec_source(reader: &mut WireReader<'_>) -> Result<BoundSource, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(BoundSource::Node(PlanNodeId::from(read_u32(reader)?.0))),
        1_u8 => Ok(BoundSource::Catalog {
            relation: dec_relation(reader)?,
            slot: dec_count(reader)?,
        }),
        2_u8 => {
            let relation = dec_relation(reader)?;
            let slot = dec_count(reader)?;
            let form = match read_tag(reader)?.0 {
                0_u8 => TreeForm::Edges,
                1_u8 => TreeForm::Elements,
                2_u8 => TreeForm::Places,
                3_u8 => TreeForm::TokenLinks,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let columns = read_vec(reader, |cur| Ok(ColumnNumber::from(read_u32(cur)?.0)))?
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

/// Encodes a single plan from the shared plan pool.
#[derive(Debug)]
pub(crate) struct PreparedEncoder<I> {
    /// Root load recorder.
    instruments: I,
    /// Encoder for steps.
    steps: StepEncoder<I>,
    /// Encoder for shapes.
    shapes: ShapeEncoder<I>,
    /// Encoder for prefixes.
    prefixes: PrefixEncoder<I>,
    /// Encoder for calls.
    calls: CallEncoder<I>,
}

impl<I: instrumentation::Instruments> PreparedEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            steps: StepEncoder::new(instruments.clone()),
            shapes: ShapeEncoder::new(instruments.clone()),
            prefixes: PrefixEncoder::new(instruments.clone()),
            calls: CallEncoder::new(instruments.clone()),
            instruments,
        }
    }

    /// Write [`BoundNodeSnapshot`].
    fn enc_node(&self, writer: &mut WireWriter, node: &BoundNodeSnapshot) {
        write_u32(writer, WireU32(node.call_id.0));
        write_u32(writer, WireU32(node.shape_id.0));
        write_slice(writer, &node.node_inputs, |buf, &id| {
            write_u32(buf, WireU32(u32::from(id)));
        });
        write_slice(writer, &node.node_sources, enc_source);
        enc_subject(writer, node.subject_scope);
        enc_summary(writer, &node.step_summary);
        let cons = match node.consumer_class {
            ConsumersSnapshot::Unused => 0_u8,
            ConsumersSnapshot::Single => 1_u8,
            ConsumersSnapshot::Shared => 2_u8,
        };
        write_tag(writer, WireTag(cons));
        enc_count(writer, node.consumers_total);
        write_slice(writer, &node.node_producers, |buf, prod| match *prod {
            ProducerSnapshot::Node(id) => {
                write_tag(buf, WireTag(0_u8));
                write_u32(buf, WireU32(u32::from(id)));
            }
            ProducerSnapshot::Relation(rel) => {
                write_tag(buf, WireTag(1_u8));
                write_u32(buf, WireU32(u32::from(rel)));
            }
            ProducerSnapshot::Frontier(frontier) => {
                write_tag(buf, WireTag(2_u8));
                write_u32(buf, WireU32(u32::from(frontier.rule)));
                enc_input_num(buf, frontier.input);
            }
            ProducerSnapshot::Hosted(host) => {
                write_tag(buf, WireTag(3_u8));
                write_u32(buf, WireU32(u32::from(host)));
            }
            ProducerSnapshot::Supplied(input) => {
                write_tag(buf, WireTag(4_u8));
                enc_input_num(buf, input);
            }
            ProducerSnapshot::Observation(obs) => {
                write_tag(buf, WireTag(5_u8));
                write_u32(buf, WireU32(u32::from(obs.rule)));
                write_u32(buf, WireU32(u32::from(obs.input)));
            }
        });
        write_slice(writer, &node.input_shapes, |buf, id| {
            write_u32(buf, WireU32(id.0));
        });
        match &node.step_binding {
            OptionalPreparedStep::Absent => write_tag(writer, WireTag(0_u8)),
            OptionalPreparedStep::Step(step) => {
                write_tag(writer, WireTag(1_u8));
                self.steps.enc_prepared_step(writer, step);
            }
        }
        match &node.node_fault {
            OptionalNodeFault::Absent => write_tag(writer, WireTag(0_u8)),
            OptionalNodeFault::Fault(fault) => {
                write_tag(writer, WireTag(1_u8));
                enc_fault(writer, fault);
            }
        }
        enc_scope(writer, node.step_lifetime);
        enc_profile(writer, &node.node_profile);
        write_u8(writer, WireU8(node.node_stop_flags.0));
        match &node.node_stop_deps {
            StopDepsSnapshot::None => write_tag(writer, WireTag(0_u8)),
            StopDepsSnapshot::One(id) => {
                write_tag(writer, WireTag(1_u8));
                write_u32(writer, WireU32(u32::from(*id)));
            }
            StopDepsSnapshot::AnyTwo(lhs, rhs) => {
                write_tag(writer, WireTag(2_u8));
                write_u32(writer, WireU32(u32::from(*lhs)));
                write_u32(writer, WireU32(u32::from(*rhs)));
            }
            StopDepsSnapshot::AnyMany(ids) => {
                write_tag(writer, WireTag(3_u8));
                write_slice(writer, ids, |buf, &id| {
                    write_u32(buf, WireU32(u32::from(id)));
                });
            }
            StopDepsSnapshot::AllOf(ids) => {
                write_tag(writer, WireTag(4_u8));
                write_slice(writer, ids, |buf, &id| {
                    write_u32(buf, WireU32(u32::from(id)));
                });
            }
        }
    }

    /// Write [`PreparedSnapshot`].
    pub(crate) fn enc_prepared(&self, writer: &mut WireWriter, snap: &PreparedSnapshot) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_prepared)).into(),
            || {
                self.shapes.enc_shapes(writer, &snap.shapes);
                write_slice(writer, &snap.regexes, |buf, pat| {
                    write_str(buf, WireStr(pat.0.as_str()));
                });
                write_slice(writer, &snap.globs, |buf, glob| {
                    write_slice(buf, &glob.compiled_patterns, |inner, pat| {
                        write_str(inner, WireStr(pat.0.as_str()));
                    });
                    write_slice(buf, &glob.interpreted, |inner, item| {
                        write_str(inner, WireStr(item.glob_pattern.0.as_str()));
                        write_u32(inner, WireU32(item.required_start.0));
                        write_u32(inner, WireU32(item.required_end.0));
                    });
                });
                self.calls
                    .enc_calls(writer, CallPool::Prepared, &snap.calls);
                write_slice(writer, &snap.symbol_sets, |buf, words| {
                    write_slice(buf, &words.0, |inner, word| {
                        write_u64(inner, WireU64(word.0));
                    });
                });
                write_len(writer, WireLen(snap.nodes.len()));
                for node in &snap.nodes {
                    self.enc_node(writer, node);
                }
                write_slice(writer, &snap.demands, enc_demand);
                write_slice(writer, &snap.rule_demands, |buf, entry| {
                    write_u32(buf, WireU32(u32::from(entry.rule)));
                    write_slice(buf, &entry.demands, enc_demand);
                });
                write_slice(writer, &snap.refused, |buf, fault| {
                    write_u32(buf, WireU32(u32::from(fault.rule)));
                    enc_fault(buf, &fault.fault);
                });
                let emit_tag = match snap.emission {
                    EmissionModeSnapshot::AdHoc => 0_u8,
                    EmissionModeSnapshot::Declared => 1_u8,
                };
                write_tag(writer, WireTag(emit_tag));
                write_slice(writer, &snap.partition_subgraphs, |buf, sub| {
                    write_u32(buf, WireU32(u32::from(sub.target_node)));
                    write_u32(buf, WireU32(u32::from(sub.target_column)));
                    write_u32(buf, WireU32(u32::from(sub.entry_id)));
                    write_u64(
                        buf,
                        WireU64(u64::try_from(usize::from(sub.keyed_source)).unwrap_or(u64::MAX)),
                    );
                    write_u32(buf, WireU32(u32::from(sub.keyed_col)));
                    write_slice(buf, &sub.external_nodes, |inner, &id| {
                        write_u32(inner, WireU32(u32::from(id)));
                    });
                    write_slice(buf, &sub.subgraph_nodes, |inner, &id| {
                        write_u32(inner, WireU32(u32::from(id)));
                    });
                });
                self.prefixes.enc_prefix(writer, &snap.prefix);
            },
        );
    }
}

/// Read [`BoundNodeSnapshot`].
fn dec_node(reader: &mut WireReader<'_>) -> Result<BoundNodeSnapshot, PackDecodeFault> {
    let call_id = CallPoolId(read_u32(reader)?.0);
    let shape_id = ShapePoolId(read_u32(reader)?.0);
    let node_inputs = read_vec(reader, |cur| Ok(PlanNodeId::from(read_u32(cur)?.0)))?;
    let node_sources = read_vec(reader, dec_source)?;
    let subject_scope = dec_subject(reader)?;
    let step_summary = dec_summary(reader)?;
    let consumer_class = match read_tag(reader)?.0 {
        0_u8 => ConsumersSnapshot::Unused,
        1_u8 => ConsumersSnapshot::Single,
        2_u8 => ConsumersSnapshot::Shared,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let consumers_total = dec_count(reader)?;
    let node_producers = read_vec(reader, |cur| match read_tag(cur)?.0 {
        0_u8 => Ok(ProducerSnapshot::Node(PlanNodeId::from(read_u32(cur)?.0))),
        1_u8 => Ok(ProducerSnapshot::Relation(RelationInput::from(
            read_u32(cur)?.0,
        ))),
        2_u8 => Ok(ProducerSnapshot::Frontier(FrontierPlace {
            rule: RuleOrdinal::from(read_u32(cur)?.0),
            input: dec_input_num(cur)?,
        })),
        3_u8 => Ok(ProducerSnapshot::Hosted(HostedNumber::from(
            read_u32(cur)?.0,
        ))),
        4_u8 => Ok(ProducerSnapshot::Supplied(dec_input_num(cur)?)),
        5_u8 => Ok(ProducerSnapshot::Observation(BoundObservationPlace {
            rule: RuleOrdinal::from(read_u32(cur)?.0),
            input: ObservationBindingId::from(read_u32(cur)?.0),
        })),
        _ => Err(PackDecodeFault::InvalidPayload),
    })?;
    let input_shapes = read_vec(reader, |cur| Ok(ShapePoolId(read_u32(cur)?.0)))?;
    let step_binding = match read_tag(reader)?.0 {
        0_u8 => OptionalPreparedStep::Absent,
        1_u8 => OptionalPreparedStep::Step(dec_prepared_step(reader)?),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let node_fault = match read_tag(reader)?.0 {
        0_u8 => OptionalNodeFault::Absent,
        1_u8 => OptionalNodeFault::Fault(dec_fault(reader)?),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let step_lifetime = dec_scope(reader)?;
    let node_profile = dec_profile(reader)?;
    let node_stop_flags = StopFlagsBits(read_u8(reader)?.0);
    let node_stop_deps = match read_tag(reader)?.0 {
        0_u8 => StopDepsSnapshot::None,
        1_u8 => StopDepsSnapshot::One(PlanNodeId::from(read_u32(reader)?.0)),
        2_u8 => StopDepsSnapshot::AnyTwo(
            PlanNodeId::from(read_u32(reader)?.0),
            PlanNodeId::from(read_u32(reader)?.0),
        ),
        3_u8 => StopDepsSnapshot::AnyMany(read_vec(reader, |cur| {
            Ok(PlanNodeId::from(read_u32(cur)?.0))
        })?),
        4_u8 => StopDepsSnapshot::AllOf(read_vec(reader, |cur| {
            Ok(PlanNodeId::from(read_u32(cur)?.0))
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

/// Read [`PreparedSnapshot`].
pub(crate) fn dec_prepared(
    reader: &mut WireReader<'_>,
) -> Result<PreparedSnapshot, PackDecodeFault> {
    let shapes = read_vec(reader, dec_shape)?;
    let regexes = read_vec(reader, |cur| Ok(PatternString(read_string(cur)?.0)))?;
    let globs = read_vec(reader, |cur| {
        Ok(GlobPoolEntry {
            compiled_patterns: read_vec(cur, |inner| Ok(PatternString(read_string(inner)?.0)))?,
            interpreted: read_vec(cur, |inner| {
                Ok(InterpretedGlobSnapshot {
                    glob_pattern: PatternString(read_string(inner)?.0),
                    required_start: GlobByteOffset(read_u32(inner)?.0),
                    required_end: GlobByteOffset(read_u32(inner)?.0),
                })
            })?,
        })
    })?;
    let calls = read_vec(reader, dec_call)?;
    let symbol_sets = read_vec(reader, |cur| {
        Ok(WordList(read_vec(cur, |inner| {
            Ok(SnapshotWord(read_u64(inner)?.0))
        })?))
    })?;
    let nodes = read_vec(reader, dec_node)?;
    let demands = read_vec(reader, dec_demand)?;
    let rule_demands = read_vec(reader, |cur| {
        Ok(RuleDemandSnapshot {
            rule: RuleOrdinal::from(read_u32(cur)?.0),
            demands: read_vec(cur, dec_demand)?,
        })
    })?;
    let refused = read_vec(reader, |cur| {
        Ok(RuleFault {
            rule: RuleOrdinal::from(read_u32(cur)?.0),
            fault: dec_fault(cur)?,
        })
    })?;
    let emission = match read_tag(reader)?.0 {
        0_u8 => EmissionModeSnapshot::AdHoc,
        1_u8 => EmissionModeSnapshot::Declared,
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let partition_subgraphs = read_vec(reader, |cur| {
        let target_node = PlanNodeId::from(read_u32(cur)?.0);
        let target_column = ColumnNumber::from(read_u32(cur)?.0);
        let entry_id = PlanNodeId::from(read_u32(cur)?.0);
        let raw_src = read_u64(cur)?.0;
        let keyed_source = SourceOrdinal::from(
            usize::try_from(raw_src).map_err(|_err| PackDecodeFault::InvalidDomain)?,
        );
        let keyed_col = ColumnNumber::from(read_u32(cur)?.0);
        let external_nodes = read_vec(cur, |inner| Ok(PlanNodeId::from(read_u32(inner)?.0)))?;
        let subgraph_nodes = read_vec(cur, |inner| Ok(PlanNodeId::from(read_u32(inner)?.0)))?;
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
    let prefix = dec_prefix(reader)?;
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
