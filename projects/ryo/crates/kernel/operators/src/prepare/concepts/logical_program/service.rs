//! Assemble borrowed logical graphs and retain their inputs across planning phases.
use crate::prepare::types::{
    BorrowedPlanLists, LogicalCapacity, LogicalNode, LogicalProgram, OwnedLogicalProgram,
    PlanInput, RuleOrdinal, SubjectScope,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::{ColumnNumber, Shape};

use super::interface::LogicalProgramServicePort;
use crate::prepare::types::{
    DeclaredInput, OwnedDeclaredSource, OwnedLogicalGraph, OwnedPlanInput, PlanInputList,
    RuleOutput, TreeInput,
};
use instrumentation::Instruments;
use ryo_table::table::types::Count;
use std::ops::IndexMut;

/// Register nodes and their inputs, and record graph ownership transfers.
pub(super) struct LogicalProgramService<I> {
    /// Observe graph capture and reconstruction.
    instruments: I,
}
impl<I: Instruments> LogicalProgramService<I> {
    /// Use the recorder supplied by this worker.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> LogicalProgramServicePort for LogicalProgramService<I> {
    fn reserve_logical(&self, program: &mut LogicalProgram<'_>, capacity: LogicalCapacity) {
        let inner = program.as_mut();
        inner.sources.reserve_exact(usize::from(capacity.sources));
        inner.nodes.reserve_exact(usize::from(capacity.nodes));
        inner.subjects.reserve_exact(usize::from(capacity.nodes));
        inner.emits.reserve_exact(usize::from(capacity.emits));
    }
    fn input<'p>(&self, program: &mut LogicalProgram<'p>, source: PlanInput<'p>, shape: Shape) {
        program
            .as_mut()
            .sources
            .push(DeclaredInput { source, shape });
    }
    fn node<'p>(&self, program: &mut LogicalProgram<'p>, node: LogicalNode<'p>) -> PlanNodeId {
        let ordinal = program.as_ref().nodes.len();
        let id = PlanNodeId::from(u32::try_from(ordinal).unwrap_or(u32::MAX));
        assert_eq!(
            NodeAddress::from(id).0,
            ordinal,
            "operator plan node ordinal exceeds u32"
        );
        program.as_mut().nodes.push(node);
        program.as_mut().subjects.push(SubjectScope::AllRows);
        id
    }
    fn emit(
        &self,
        program: &mut LogicalProgram<'_>,
        rule: RuleOrdinal,
        node: PlanNodeId,
        column: ColumnNumber,
    ) {
        program
            .as_mut()
            .emits
            .push(RuleOutput { rule, node, column });
    }
    fn subject(&self, program: &mut LogicalProgram<'_>, node: PlanNodeId, scope: SubjectScope) {
        *IndexMut::index_mut(&mut program.as_mut().subjects, NodeAddress::from(node).0) = scope;
    }
    fn capture_logical(&self, program: &LogicalProgram<'_>) -> OwnedLogicalProgram {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::capture_logical)).into(),
            || {
                let inner = program.as_ref();
                let mut calls = Vec::with_capacity(inner.nodes.len());
                let mut node_inputs = Vec::with_capacity(inner.nodes.len());
                let mut scopes = Vec::with_capacity(inner.nodes.len());
                for node in &inner.nodes {
                    calls.push(node.call.clone());
                    node_inputs.push(node.inputs.0.iter().copied().map(own_plan_input).collect());
                    scopes.push(node.scope);
                }
                let sources = inner
                    .sources
                    .iter()
                    .map(|decl| OwnedDeclaredSource {
                        input: own_plan_input(decl.source),
                        shape: decl.shape.clone(),
                    })
                    .collect();
                OwnedLogicalProgram(OwnedLogicalGraph {
                    calls,
                    node_inputs,
                    scopes,
                    sources,
                    emits: inner.emits.clone(),
                    subjects: inner.subjects.clone(),
                })
            },
        )
    }
    fn borrow_owned_lists<'p>(&self, owned: &'p OwnedLogicalProgram) -> BorrowedPlanLists<'p> {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::borrow_owned_lists)).into(),
            || {
                BorrowedPlanLists(
                    owned
                        .0
                        .node_inputs
                        .iter()
                        .map(|list| list.iter().map(borrow_owned_input).collect())
                        .collect(),
                )
            },
        )
    }
    fn build_borrowed_logical<'p>(
        &self,
        owned: &'p OwnedLogicalProgram,
        lists: &'p BorrowedPlanLists<'p>,
    ) -> LogicalProgram<'p> {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::build_borrowed_logical)).into(),
            || {
                let graph = &owned.0;
                let mut program = LogicalProgram::default();
                self.reserve_logical(
                    &mut program,
                    LogicalCapacity {
                        sources: Count::from(graph.sources.len()),
                        nodes: Count::from(graph.calls.len()),
                        emits: Count::from(graph.emits.len()),
                    },
                );
                for decl in &graph.sources {
                    self.input(
                        &mut program,
                        borrow_owned_input(&decl.input),
                        decl.shape.clone(),
                    );
                }
                for ((call, inputs), &scope) in graph.calls.iter().zip(&lists.0).zip(&graph.scopes)
                {
                    let _id = self.node(
                        &mut program,
                        LogicalNode {
                            call,
                            inputs: PlanInputList(inputs.as_slice()),
                            scope,
                        },
                    );
                }
                for (idx, &scope) in graph.subjects.iter().enumerate() {
                    if let Ok(raw) = u32::try_from(idx) {
                        self.subject(&mut program, PlanNodeId::from(raw), scope);
                    }
                }
                for emit_rec in &graph.emits {
                    self.emit(&mut program, emit_rec.rule, emit_rec.node, emit_rec.column);
                }
                program
            },
        )
    }
}

/// Convert a borrowed [`PlanInput`] into an owned [`OwnedPlanInput`].
fn own_plan_input(input: PlanInput<'_>) -> OwnedPlanInput {
    match input {
        PlanInput::Frontier(place) => OwnedPlanInput::Frontier(place),
        PlanInput::Hosted(host) => OwnedPlanInput::Hosted(host),
        PlanInput::Supplied(idx) => OwnedPlanInput::Supplied(idx),
        PlanInput::Node(id) => OwnedPlanInput::Node(id),
        PlanInput::Observation(obs) => OwnedPlanInput::Observation(obs),
        PlanInput::Relation(rel) => OwnedPlanInput::Relation(rel),
        PlanInput::Catalog {
            input,
            relation,
            slot,
        } => OwnedPlanInput::Catalog {
            input,
            relation,
            slot,
        },
        PlanInput::Tree(tree) => OwnedPlanInput::Tree {
            relation: tree.relation,
            catalog: tree.catalog,
            slot: tree.slot,
            form: tree.form,
            columns: tree.columns.into(),
        },
    }
}

/// Borrow an [`OwnedPlanInput`] as a [`PlanInput`].
fn borrow_owned_input(input: &OwnedPlanInput) -> PlanInput<'_> {
    match input {
        OwnedPlanInput::Frontier(place) => PlanInput::Frontier(*place),
        OwnedPlanInput::Hosted(host) => PlanInput::Hosted(*host),
        OwnedPlanInput::Supplied(idx) => PlanInput::Supplied(*idx),
        OwnedPlanInput::Node(id) => PlanInput::Node(*id),
        OwnedPlanInput::Observation(obs) => PlanInput::Observation(*obs),
        OwnedPlanInput::Relation(rel) => PlanInput::Relation(*rel),
        OwnedPlanInput::Catalog {
            input,
            relation,
            slot,
        } => PlanInput::Catalog {
            input: *input,
            relation: *relation,
            slot: *slot,
        },
        OwnedPlanInput::Tree {
            relation,
            catalog,
            slot,
            form,
            columns,
        } => PlanInput::Tree(TreeInput {
            relation: *relation,
            catalog: *catalog,
            slot: *slot,
            form: *form,
            columns,
        }),
    }
}
