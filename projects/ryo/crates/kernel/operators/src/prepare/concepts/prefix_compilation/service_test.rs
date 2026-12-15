//! Unit proofs for `prepare::concepts::prefix_compilation::service` CSR compilation and deduplication.
#![cfg(test)]
use super::interface::PrefixCompilationServicePort as _;
use crate::compare::types::{LiteralWord, Scalar, SourceAlias};
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::types::{OperatorCall, SelectArguments, UnionArguments};
use crate::prepare::concepts::prefix::schema::{CompiledExpr, PrefixCompiler, StepResult};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixAtom, PrefixCondition, PrefixDispatchOffset, PrefixMatcher, PrefixMatcherId,
};
use crate::prepare::concepts::prefix_anchors::service as prefix_anchors;
use crate::prepare::concepts::prefix_binding::interface::PrefixBindingServicePort as _;
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_joins::schema::PairSelectCtx;
use crate::prepare::service::PrepareService;
use crate::prepare::types::{BoundGraph, FaultRisk, PlanInput};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

#[test]
fn csr_dispatch_indexes_each_matching_kind() {
    let kit = Off;
    let words = ryo_symbols::factory::new(kit);
    let dictionary = words.layer(&FrozenDictionary::default());
    let service = PrepareService::new(
        crate::test_worker::kernels(words.clone(), kit),
        words,
        crate::builder::relation_catalog(kit),
        kit,
    );
    let empty = service
        .prefix_compiler()
        .compile_program(&BoundGraph::default(), &[], &dictionary);
    assert!(empty.matchers.is_empty());
    assert!(empty.kind_offsets.is_empty());

    let matchers = [
        PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(10)]),
                condition: PrefixCondition::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        },
        PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(10), LiteralWord(20)]),
                condition: PrefixCondition::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        },
    ];
    let kind_words = [CellWord::from(10_u64), CellWord::from(20_u64)];
    let mut offsets: Vec<PrefixDispatchOffset> = Vec::new();
    let mut entries: Vec<PrefixMatcherId> = Vec::new();
    prefix_anchors::build_kind_dispatch(&matchers, &kind_words, &mut offsets, &mut entries);
    assert_eq!(
        offsets,
        vec![
            PrefixDispatchOffset(0),
            PrefixDispatchOffset(2),
            PrefixDispatchOffset(3)
        ]
    );
    assert_eq!(
        entries,
        vec![PrefixMatcherId(0), PrefixMatcherId(1), PrefixMatcherId(1)]
    );
}

#[test]
fn distinct_projection_can_cross_a_fused_union_but_all_cannot() {
    let kit = Off;
    let words = ryo_symbols::factory::new(kit);
    let owner = PrepareService::new(
        crate::test_worker::kernels(words.clone(), kit),
        words.clone(),
        crate::builder::relation_catalog(kit),
        kit,
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let args = SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    };
    let work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        words,
        &[
            (
                &OperatorCall::Union(UnionArguments {
                    left: 0.into(),
                    right: 1.into(),
                    extra: Vec::new(),
                }),
                &[PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            ),
            (
                &OperatorCall::Select(args.clone()),
                &[PlanInput::Node(0.into())],
            ),
        ],
        &[shape.clone(), shape.clone()],
        Vec::new(),
        kit,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    assert_eq!(bound.profile.subgraph_may_fault, FaultRisk::Clean);
    let branches = [17_u64, 19].map(|kind| {
        let mut branch = prefix_fields::tree_source_chain(0.into(), &[], &shape).unwrap();
        branch.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        branch
    });
    let unions = [Some(Vec::from(branches))];
    let attempt = |multiplicity| {
        let selection = Selection {
            admission: None,
            candidates: Candidates::All,
            values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Node)],
            condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
            multiplicity,
        };
        let context = PairSelectCtx {
            graph: work.plan.as_ref(),
            bound,
            selection: &selection,
            args: &args,
            chains: &[],
        };
        owner.prefix_compiler().compile_select_step(
            &context,
            &unions,
            &work.context.dictionary,
            &mut PrefixCompiler::default(),
        )
    };
    assert!(attempt(Multiplicity::All).is_none());
    let Some(StepResult::Union(projected)) = attempt(Multiplicity::Distinct) else {
        panic!("expected a fused distinct projection")
    };
    assert_eq!(projected.len(), 2_usize);
}
