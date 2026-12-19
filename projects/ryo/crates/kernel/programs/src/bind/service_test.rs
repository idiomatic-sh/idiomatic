//! Unit tests for owner-side program binding, selectors, determinism, and kind-word forwarding.
use super::interface::BindServicePort;
use super::types::BoundPrograms;
use crate::bind::types::BoundBindingsView;
use crate::bind::types::BoundCrossingsView;
use crate::bind::types::BoundCutView;
use crate::bind::types::BoundEmitView;
use crate::bind::types::BoundInputView;
use crate::bind::types::BoundNodeView;
use crate::bind::types::BoundParts;
use crate::bind::types::BoundPlanView;
use crate::bind::types::BoundReadsView;
use crate::load::types::PlanLookup;
use crate::load::types::ProgramSymbolsView;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_symbols::lookup::types::TextCount;

use super::types::BindEntry;
use super::types::BindLanguage;
use super::types::BindRequest;
use super::types::BoundCrossing;
use super::types::BoundEmit;
use super::types::BoundKey;
use super::types::BoundRule;
use super::types::FilledRead;
use super::types::InputSource;
use super::types::RuleReads;
use super::types::TreeNeed;
use crate::cases;
use crate::cases::MissingBinding;
use crate::cases::MockLower;
use crate::cases::MockPrepare;
use crate::cases::base;
use crate::cases::catalog_rel;
use crate::cases::local_rule;
use crate::cases::plan_rel;
use crate::composition::BindParts;
use crate::composition::LoadParts;
use crate::load::interface::LoadServicePort as _;
use crate::load::types::LoadRequest;
use crate::load::types::PackSource;
use crate::load::types::Programs;
use crate::load::types::RuleSource;
use crate::lower_fixture;
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Off;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::partition::types::RuleCut;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;

use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;

/// Recording [`Prepare`] mock capturing forwarded `kind_words`.
#[derive(Clone, Default)]
struct KindWordsPrepare(Arc<Mutex<Vec<Vec<Count>>>>);

impl Prepare for KindWordsPrepare {
    fn prepare(
        &self,
        _p: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        _dict: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        cases::lock(&self.0).push(
            kind_words
                .iter()
                .map(|w| Count::from(usize::try_from(u64::from(*w)).unwrap_or(usize::MAX)))
                .collect(),
        );
        Ok(PreparedProgram::default())
    }
}

#[test]
fn bound_programs_constructor_exposes_all_selectors() {
    let ord0 = RuleOrdinal::from(0_u32);
    let b0 = BindingNumber(Count::from(0_usize));
    let node0 = PlanNodeId::from(0_u32);
    let crossing = BoundCrossing {
        keys: vec![BoundKey {
            column: ColumnNumber::from(0_u32),
            word: TextId::from(7_u32),
        }]
        .into_boxed_slice(),
    };
    let bound_emit = BoundEmit {
        node: node0,
        subject: ColumnNumber::from(0_u32),
        key: vec![ColumnNumber::from(1_u32)].into_boxed_slice(),
    };
    let entry = BindEntry {
        rule: ord0,
        binding: b0,
        result: Ok(BoundRule {
            emit: bound_emit.clone(),
            cut: RuleCut::FileLocal,
            reads: RuleReads {
                filled: vec![FilledRead {
                    relation: Relation::Function,
                    demand: ryo_operators::prepare::types::Demand::Columns(ColumnSet(Box::new([]))),
                }]
                .into_boxed_slice(),
                declared: Box::new([]),
                tree: vec![TreeNeed::Words].into_boxed_slice(),
                hosted: Box::new([]),
            },
            crossings: vec![crossing.clone()].into_boxed_slice(),
        }),
    };
    let constructed = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::from([(b0, vec![node0])])),
        inputs: vec![InputSource::Filled(Relation::Function)],
        bindings: vec![entry],
    });
    assert_eq!(BoundBindingsView::from((&constructed, ord0)).0, &[b0]);
    assert!(
        PreparedOverview::from(BoundPlanView::from(&constructed).0)
            .refused
            .is_empty()
    );
    assert!(matches!(
        BoundCutView::from((&constructed, b0))
            .0
            .expect("recorded program metadata"),
        RuleCut::FileLocal
    ));
    assert_eq!(
        BoundEmitView::from((&constructed, b0))
            .0
            .expect("recorded program metadata"),
        &bound_emit
    );
    assert_eq!(
        BoundNodeView::from((&constructed, b0, StepNumber::from(0_usize)))
            .0
            .expect("recorded program metadata"),
        node0
    );
    assert_eq!(
        BoundInputView::from((&constructed, RelationInput::from(0_u32))).0,
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(
        BoundCrossingsView::from((&constructed, b0))
            .0
            .expect("recorded program metadata"),
        &[crossing]
    );
    let Ok(rule_reads) = BoundReadsView::from((&constructed, b0)).0 else {
        panic!("expected accepted reads");
    };
    assert_eq!(rule_reads.filled.len(), 1);
    assert_eq!(rule_reads.tree.as_ref(), &[TreeNeed::Words]);
}

#[test]
fn public_compiled_independent_rules_keep_exact_per_rule_source_declarations() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let loaded = lower_fixture::build_programs(
        vec![
            plan_rel("alpha-decl", RelationSource::Declared),
            plan_rel("beta-decl", RelationSource::Declared),
            catalog_rel(Relation::Function),
            plan_rel(
                "caller-h",
                RelationSource::Hosted(HostedNumber::from(0_u32)),
            ),
        ],
        vec![
            local_rule(ord0, vec![base(0), base(2)], 0),
            local_rule(ord1, vec![base(1), base(3)], 0),
        ],
    );
    let [b0, b1] = [0_usize, 1].map(|i| BindingNumber(Count::from(i)));
    let lang = cases::sample_language();
    let workers = [
        cases::ordinary_worker(ord0, b0),
        cases::ordinary_worker(ord1, b1),
    ];
    let bound = lower_fixture::bind_with(
        &loaded,
        BindLanguage::Claimed(&lang),
        &workers,
        MockPrepare::default(),
    );
    let r0 = BoundReadsView::from((&bound, b0))
        .0
        .unwrap_or_else(|err| panic!("b0 must succeed: {err}"));
    let r1 = BoundReadsView::from((&bound, b1))
        .0
        .unwrap_or_else(|err| panic!("b1 must succeed: {err}"));
    assert_eq!(
        r0.declared.as_ref(),
        &[RelationName::from("alpha-decl".to_owned())]
    );
    assert_eq!(r0.filled.len(), 1);
    assert_eq!(r0.filled[0].relation, Relation::Function);
    assert!(r0.hosted.is_empty());
    assert_eq!(
        r1.declared.as_ref(),
        &[RelationName::from("beta-decl".to_owned())]
    );
    assert!(r1.filled.is_empty());
    assert_eq!(r1.hosted.as_ref(), &[HostedNumber::from(0_u32)]);
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(0_u32))).0,
        InputSource::Named(RelationName::from("alpha-decl".to_owned()))
    );
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(2_u32))).0,
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(
        BoundInputView::from((&bound, RelationInput::from(3_u32))).0,
        InputSource::Hosted(HostedNumber::from(0_u32))
    );
}

#[test]
fn two_binds_give_equal_reads() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = lower_fixture::build_programs(
        vec![
            catalog_rel(Relation::Function),
            plan_rel("alpha-decl", RelationSource::Declared),
        ],
        vec![local_rule(ord, vec![base(0), base(1)], 0)],
    );
    let binder = crate::composition::bind(BindParts {
        lower: MockLower::empty(lower_fixture::real_lower()),
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            crate::composition::symbols(Off),
        ),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .binder();
    let b0 = BindingNumber(Count::from(0_usize));
    let lang = cases::sample_language();
    let workers = [cases::ordinary_worker(ord, b0)];
    let req = BindRequest {
        language: BindLanguage::Claimed(&lang),
        bindings: &workers,
        kind_words: &[],
    };
    let mut w1 = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let mut w2 = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let first = binder.bind(&loaded, req, &mut w1);
    let second = binder.bind(&loaded, req, &mut w2);
    let r1 = BoundReadsView::from((&first, b0))
        .0
        .unwrap_or_else(|err| panic!("first bind succeeds: {err}"));
    let r2 = BoundReadsView::from((&second, b0))
        .0
        .unwrap_or_else(|err| panic!("second bind succeeds: {err}"));
    assert_eq!(r1.declared, r2.declared);
    assert_eq!(r1.tree, r2.tree);
    assert_eq!(r1.hosted, r2.hosted);
    assert_eq!(r1.filled.len(), r2.filled.len());
    assert_eq!(
        BoundEmitView::from((&first, b0))
            .0
            .expect("recorded program metadata"),
        BoundEmitView::from((&second, b0))
            .0
            .expect("recorded program metadata")
    );
    assert_eq!(
        BoundInputView::from((&first, RelationInput::from(0_u32))).0,
        BoundInputView::from((&second, RelationInput::from(0_u32))).0
    );
    let _p1 = BoundPlanView::from(&first).0;
    let _p2 = BoundPlanView::from(&second).0;
}

#[test]
fn bind_passes_kind_words_only_for_claimed_language() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = lower_fixture::build_programs(
        vec![catalog_rel(Relation::Function)],
        vec![local_rule(ord, vec![base(0)], 0)],
    );
    let prepare = KindWordsPrepare::default();
    let binder = crate::composition::bind(BindParts {
        lower: MockLower::empty(lower_fixture::real_lower()),
        prepare: prepare.clone(),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .binder();
    let b0 = BindingNumber(Count::from(0_usize));
    let lang = cases::sample_language();
    let workers = [cases::ordinary_worker(ord, b0)];
    let kind_words = [CellWord::from(10_u64), CellWord::from(20_u64)];
    let mut words = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let _claimed = binder.bind(
        &loaded,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &workers,
            kind_words: &kind_words,
        },
        &mut words,
    );
    let _unclaimed = binder.bind(
        &loaded,
        BindRequest {
            language: BindLanguage::Unclaimed,
            bindings: &workers,
            kind_words: &kind_words,
        },
        &mut words,
    );
    let seen = cases::lock(&prepare.0).clone();
    assert_eq!(
        seen[0].as_slice(),
        &[Count::from(10_usize), Count::from(20_usize)]
    );
    assert_eq!(seen[1].as_slice(), &[]);
}

/// Counting [`Prepare`] wrapper around real `PrepareService` counting prepare invocations.
#[derive(Clone, Default)]
struct CountingPrepare(Arc<Mutex<usize>>);

impl Prepare for CountingPrepare {
    fn prepare(
        &self,
        program: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        *cases::lock(&self.0) += 1_usize;
        crate::prepare::preparation(crate::composition::symbols(Off), Off)
            .prepare(program, kind_words, symbols)
    }
}

fn load_programs_with_sliced_rule() -> Programs {
    let load_svc = crate::composition::load(LoadParts {
        parse: ryo_ryoql::factory::new(crate::graph::reader(Off), Off),
        lower: lower_fixture::real_lower(),
        prepare: crate::prepare::preparation(crate::composition::symbols(Off), Off),
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .loader();
    let catalog = QueryModuleCatalog::try_from(Vec::new()).expect("empty module catalog");
    let id0 = cases::rule_id("r_local");
    let id1 = cases::rule_id("r_sliced");
    let text0 = RuleText::Written(QueryText::from(
        "let f = select file, span from \"function\";\nemit f subject \"file\" key(\"span\");"
            .to_owned(),
    ));
    let text1 = RuleText::Written(QueryText::from(
        "let p = select file from \"module-identity\";\nlet f = select file, span from \"function\";\nlet j = select fl.file as file, fl.span as span from f as fl join p as pk on fl.file = pk.file;\nemit j subject \"file\" key(\"span\");"
            .to_owned(),
    ));
    let rules = [
        RuleSource {
            rule: &id0,
            role: RuleRole::Emits,
            text: &text0,
            parameters: &[],
            ordinal: RuleOrdinal::from(0_u32),
            observes: &[],
            tables: &[],
        },
        RuleSource {
            rule: &id1,
            role: RuleRole::Emits,
            text: &text1,
            parameters: &[],
            ordinal: RuleOrdinal::from(1_u32),
            observes: &[],
            tables: &[],
        },
    ];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let loaded = load_svc.load(LoadRequest {
        packs: &packs,
        languages: &[],
        hosted: &[],
    });
    assert!(
        loaded.refused.is_empty(),
        "expected both rules admitted: {:?}",
        loaded.refused
    );
    let planned1 = PlanLookup::from((&loaded.programs, RuleOrdinal::from(1_u32)))
        .0
        .expect("rule 1 planned");
    assert!(
        matches!(
            planned1.rule.slice,
            ryo_plan::partition::types::RuleSlice::Sliced(_)
        ),
        "expected rule 1 to be RuleSlice::Sliced, got slice={:?}, cut={:?}, scopes={:?}",
        planned1.rule.slice,
        planned1.rule.cut,
        planned1.rule.scopes
    );
    loaded.programs
}

#[test]
fn file_slice_bindings_share_one_prepared_program_across_sibling_groups() {
    let programs = load_programs_with_sliced_rule();
    let ord0 = RuleOrdinal::from(0_u32);
    let ord1 = RuleOrdinal::from(1_u32);
    let b0 = BindingNumber(Count::from(0_usize));
    let b1 = BindingNumber(Count::from(1_usize));
    let prepare = CountingPrepare::default();
    let binder = crate::composition::bind(BindParts {
        lower: lower_fixture::real_lower(),
        prepare: prepare.clone(),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .binder();
    let lang = cases::sample_language();

    // Group 1 binds both ordinary rule0 and FileSlice rule1.
    let group1_workers = [
        cases::ordinary_worker(ord0, b0),
        WorkerRule {
            rule: ord1,
            given: Vec::new(),
            binding: b1,
            slice: BindingSlice::FileSlice,
        },
    ];
    // Group 2 (different language / subset) binds ONLY FileSlice rule1 at b0.
    let group2_workers = [WorkerRule {
        rule: ord1,
        given: Vec::new(),
        binding: b0,
        slice: BindingSlice::FileSlice,
    }];

    let bind_group = |bindings: &[WorkerRule]| {
        let mut words =
            crate::composition::symbols(Off).seeded(ProgramSymbolsView::from(&programs).0);
        binder.bind(
            &programs,
            BindRequest {
                language: BindLanguage::Claimed(&lang),
                bindings,
                kind_words: &[],
            },
            &mut words,
        )
    };
    let bound1 = bind_group(&group1_workers);
    let bound2 = bind_group(&group2_workers);
    let bound3 = bind_group(&group1_workers);

    let _r1 = BoundReadsView::from((&bound1, b1))
        .0
        .unwrap_or_else(|err| panic!("FileSlice rule1 must be accepted in claimed group: {err}"));
    let _r2 = BoundReadsView::from((&bound2, b0))
        .0
        .unwrap_or_else(|err| panic!("FileSlice rule1 must be accepted in unclaimed group: {err}"));
    assert_eq!(
        *cases::lock(&prepare.0),
        1_usize,
        "FileSlice shared plan must be prepared exactly once across all sibling groups"
    );
    assert!(
        std::ptr::eq(
            BoundPlanView::from(&bound1).0,
            BoundPlanView::from(&bound2).0
        ) && std::ptr::eq(
            BoundPlanView::from(&bound1).0,
            BoundPlanView::from(&bound3).0
        ),
        "all sibling language groups must Arc-share the exact same FileSlice PreparedProgram"
    );
    assert_eq!(
        PreparedNode::from((
            BoundPlanView::from(&bound2).0,
            BoundEmitView::from((&bound2, b0))
                .0
                .expect("recorded program metadata")
                .node
        ))
        .scope,
        ryo_operators::prepare::types::StepScope::PerFile,
        "FileSlice binding must preserve PerFile step lifetime on sliced project steps"
    );

    // Dropping all BoundPrograms releases the weak cache so nothing leaks across queries.
    drop(bound1);
    drop(bound2);
    drop(bound3);
    let _rebuilt = bind_group(&group2_workers);
    assert_eq!(
        *cases::lock(&prepare.0),
        2_usize,
        "dropping all BoundPrograms must release the weak cache entry"
    );
}

#[test]
fn a_missing_rule_is_retained_by_binding_number() {
    let dictionaries = crate::composition::symbols(Off);
    let classification = super::concepts::classification::factory::new(
        crate::graph::relations(Off),
        dictionaries.clone(),
        Off,
    );
    let merge = super::concepts::binding_merge::factory::new(Off);
    check(&super::factory::new(
        lower_fixture::real_lower(),
        ryo_operators::prepare::concepts::logical_program::factory::new(Off),
        lower_fixture::scripted_prepare(MockPrepare::default(), dictionaries.clone()),
        classification,
        merge,
        dictionaries,
        Off,
    ));
}
fn check(service: &impl BindServicePort) {
    let programs = lower_fixture::build_programs(Vec::new(), Vec::new());
    let binding = BindingNumber(5.into());
    let workers = [cases::ordinary_worker(RuleOrdinal::from(73_u32), binding)];
    let mut words = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let request = BindRequest {
        language: BindLanguage::Unclaimed,
        bindings: &workers,
        kind_words: &[],
    };

    let expected = MissingBinding(binding);
    assert_eq!(service.bind(&programs, request, &mut words), expected);
}

#[test]
fn reuse_requires_an_identical_seed_and_no_language_overrides() {
    let programs = load_programs_with_sliced_rule();
    let seed = ProgramSymbolsView::from(&programs).0;
    let symbols = crate::composition::symbols(Off);
    let mut unrelated = symbols.layer(&FrozenDictionary::default());
    let count = u32::try_from(u64::from(TextCount::from(seed))).expect("fixture fits");
    assert!(count > 2);
    for index in 0..count {
        let id = TextId::from(index);
        let text: &[u8] = if index == 1 {
            b"not-the-seed"
        } else {
            &seed[id]
        };
        assert_eq!(symbols.reserve(&mut unrelated, text.into()), id);
    }
    let prepare = CountingPrepare::default();
    let binder = crate::composition::bind(BindParts {
        lower: lower_fixture::real_lower(),
        prepare: prepare.clone(),
        catalog: crate::graph::relations(Off),
        dictionaries: symbols.clone(),
        instruments: Off,
    })
    .binder();
    let language = cases::sample_language();
    let worker = cases::ordinary_worker(0_u32.into(), BindingNumber(Count::from(0_usize)));
    let bind = |words: &mut Dictionary, kind_words: &[CellWord]| {
        binder.bind(
            &programs,
            BindRequest {
                language: BindLanguage::Claimed(&language),
                bindings: std::slice::from_ref(&worker),
                kind_words,
            },
            words,
        )
    };
    let _same = bind(&mut symbols.seeded(seed), &[]);
    assert_eq!(*cases::lock(&prepare.0), 0);
    let _different = bind(&mut unrelated, &[]);
    assert_eq!(*cases::lock(&prepare.0), 1);
    let _claimed = bind(&mut symbols.seeded(seed), &[CellWord::from(10_u64)]);
    assert_eq!(*cases::lock(&prepare.0), 2);
}
