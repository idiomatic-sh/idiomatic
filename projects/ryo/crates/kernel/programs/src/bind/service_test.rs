//! Unit tests for owner-side program binding, selectors, determinism, and kind-word forwarding.

use super::interface::Bind as _;
use super::service::{
    BindEnv, BindService, bindings, bound_programs, crossings, cut, emit, input, node, plan, reads,
};
use super::types::{
    BindEntry, BindLanguage, BindRequest, BoundCrossing, BoundEmit, BoundKey, BoundRule,
    FilledRead, InputSource, RuleReads, TreeNeed,
};
use crate::cases::{
    MockLower, MockPrepare, TestEnv, base, bind_with, build_programs, catalog_rel, local_rule,
    lock, ordinary_worker, plan_rel, sample_language,
};
use instrumentation::Off;
use ryo_operators::{
    ColumnSet, HostedNumber, LogicalProgram, OperatorFault, PlanNodeId, Prepare, PreparedProgram,
    RelationInput, RuleOrdinal, StepNumber,
};
use ryo_plan::{
    lower::types::{BindingNumber, RelationSource},
    partition::types::RuleCut,
};
use ryo_relations::{CatalogService, catalog::types::Relation, description::types::RelationName};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellWord, Count},
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Recording [`Prepare`] mock capturing forwarded `kind_words`.
#[derive(Clone, Default)]
struct KindWordsPrepare(Arc<Mutex<Vec<Vec<Count>>>>);

impl Prepare for KindWordsPrepare {
    fn prepare(
        &self,
        _p: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        _dict: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        lock(&self.0).push(
            kind_words
                .iter()
                .map(|w| Count::from(usize::try_from(u64::from(*w)).unwrap_or(usize::MAX)))
                .collect(),
        );
        Ok(PreparedProgram::default())
    }
}

/// Bind environment recording `kind_words`.
struct KindWordsBindEnv<D>(std::marker::PhantomData<D>);
impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> BindEnv
    for KindWordsBindEnv<D>
{
    type Dictionaries = D;
    type Lower = MockLower;
    type Prepare = KindWordsPrepare;
    type Catalog = CatalogService;
    type Instruments = Off;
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
                    demand: ryo_operators::Demand::Columns(ColumnSet(Box::new([]))),
                }]
                .into_boxed_slice(),
                declared: Box::new([]),
                tree: vec![TreeNeed::Words].into_boxed_slice(),
                hosted: Box::new([]),
            },
            crossings: vec![crossing.clone()].into_boxed_slice(),
        }),
    };
    let constructed = bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::from([(b0, vec![node0])])),
        vec![InputSource::Filled(Relation::Function)],
        vec![entry],
    );
    assert_eq!(bindings(&constructed, ord0), &[b0]);
    assert!(ryo_operators::prepare::service::refused(plan(&constructed)).is_empty());
    assert!(matches!(cut(&constructed, b0), RuleCut::FileLocal));
    assert_eq!(emit(&constructed, b0), &bound_emit);
    assert_eq!(node(&constructed, b0, StepNumber::from(0_usize)), node0);
    assert_eq!(
        input(&constructed, RelationInput::from(0_u32)),
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(crossings(&constructed, b0), &[crossing]);
    let Ok(rule_reads) = reads(&constructed, b0) else {
        panic!("expected accepted reads");
    };
    assert_eq!(rule_reads.filled.len(), 1);
    assert_eq!(rule_reads.tree.as_ref(), &[TreeNeed::Words]);
}

#[test]
fn public_compiled_independent_rules_keep_exact_per_rule_source_declarations() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let loaded = build_programs(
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
    let lang = sample_language();
    let workers = [ordinary_worker(ord0, b0), ordinary_worker(ord1, b1)];
    let bound = bind_with(
        &loaded,
        BindLanguage::Claimed(&lang),
        &workers,
        MockPrepare::default(),
    );
    let r0 = reads(&bound, b0).unwrap_or_else(|err| panic!("b0 must succeed: {err}"));
    let r1 = reads(&bound, b1).unwrap_or_else(|err| panic!("b1 must succeed: {err}"));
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
        input(&bound, RelationInput::from(0_u32)),
        InputSource::Named(RelationName::from("alpha-decl".to_owned()))
    );
    assert_eq!(
        input(&bound, RelationInput::from(2_u32)),
        InputSource::Filled(Relation::Function)
    );
    assert_eq!(
        input(&bound, RelationInput::from(3_u32)),
        InputSource::Hosted(HostedNumber::from(0_u32))
    );
}

#[test]
fn two_binds_give_equal_reads() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = build_programs(
        vec![
            catalog_rel(Relation::Function),
            plan_rel("alpha-decl", RelationSource::Declared),
        ],
        vec![local_rule(ord, vec![base(0), base(1)], 0)],
    );
    let binder = BindService::<crate::cases::ServiceEnv<_>>::new(
        MockLower::empty(),
        MockPrepare::default().bind(ryo_symbols::factory::new(Off)),
        CatalogService,
        ryo_symbols::factory::new(Off),
        Off,
    );
    let b0 = BindingNumber(Count::from(0_usize));
    let lang = sample_language();
    let workers = [ordinary_worker(ord, b0)];
    let req = BindRequest {
        language: BindLanguage::Claimed(&lang),
        bindings: &workers,
        kind_words: &[],
    };
    let mut w1 = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut w2 = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let first = binder.bind(&loaded, req, &mut w1);
    let second = binder.bind(&loaded, req, &mut w2);
    let r1 = reads(&first, b0).unwrap_or_else(|err| panic!("first bind succeeds: {err}"));
    let r2 = reads(&second, b0).unwrap_or_else(|err| panic!("second bind succeeds: {err}"));
    assert_eq!(r1.declared, r2.declared);
    assert_eq!(r1.tree, r2.tree);
    assert_eq!(r1.hosted, r2.hosted);
    assert_eq!(r1.filled.len(), r2.filled.len());
    assert_eq!(emit(&first, b0), emit(&second, b0));
    assert_eq!(
        input(&first, RelationInput::from(0_u32)),
        input(&second, RelationInput::from(0_u32))
    );
    let _p1 = plan(&first);
    let _p2 = plan(&second);
}

#[test]
fn bind_passes_kind_words_only_for_claimed_language() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = build_programs(
        vec![catalog_rel(Relation::Function)],
        vec![local_rule(ord, vec![base(0)], 0)],
    );
    let prepare = KindWordsPrepare::default();
    let binder = BindService::<KindWordsBindEnv<_>>::new(
        MockLower::empty(),
        prepare.clone(),
        CatalogService,
        ryo_symbols::factory::new(Off),
        Off,
    );
    let b0 = BindingNumber(Count::from(0_usize));
    let lang = sample_language();
    let workers = [ordinary_worker(ord, b0)];
    let kind_words = [CellWord::from(10_u64), CellWord::from(20_u64)];
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
    let seen = lock(&prepare.0).clone();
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
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        *lock(&self.0) += 1_usize;
        ryo_operators::PrepareService::new(
            ryo_operators::KernelsService::new(
                &ryo_operators::OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    Off,
                ),
                ryo_operators::CompareService::new(ryo_operators::FunctionItems::all(), Off),
                ryo_symbols::factory::new(Off),
                Off,
            ),
            ryo_symbols::factory::new(Off),
            Off,
        )
        .prepare(program, kind_words, symbols)
    }
}

/// Real load + counting bind environment to verify `SharedSlicePlan` reuse across sibling groups.
struct CountingBindEnv<D>(std::marker::PhantomData<D>);
impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>>
    crate::load::service::LoadEnv for CountingBindEnv<D>
{
    type Dictionaries = D;
    type Parse = ryo_ryoql::ParseService<ryo_ryoql::RyoQlSyntaxService<TestEnv>, Off>;
    type Lower = ryo_plan::LowerService<TestEnv>;
    type Prepare = ryo_operators::PrepareService<
        ryo_operators::KernelsService<ryo_operators::CompareService<Off>, Off, D>,
        Off,
        D,
    >;
    type Terms = ryo_relations::TermsService;
    type Instruments = Off;
}
impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> BindEnv
    for CountingBindEnv<D>
{
    type Dictionaries = D;
    type Lower = ryo_plan::LowerService<TestEnv>;
    type Prepare = CountingPrepare;
    type Catalog = CatalogService;
    type Instruments = Off;
}

fn real_lower_for_test() -> ryo_plan::LowerService<TestEnv> {
    ryo_plan::factory::new(ryo_plan::LowerParts {
        sessions: TestEnv {
            catalog: CatalogService,
            operators: ryo_operators::OperatorCatalogService::new(
                ryo_operators::OperatorItems::all(),
                Off,
            ),
            instruments: Off,
        },
        expand: crate::cases::expansion(
            ryo_operators::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            ryo_operators::CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            ryo_relations::DescriptionService,
            ryo_relations::TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: ryo_plan::passes::service::PassesService::new(Off),
        partition: ryo_plan::partition::service::PartitionService::new(Off),
        instruments: Off,
    })
    .lower()
}

fn load_programs_with_sliced_rule() -> crate::load::types::Programs {
    use crate::load::interface::Load as _;
    use crate::load::service::LoadService;
    use crate::load::types::{LoadRequest, PackSource, RuleSource};
    use ryo_plan::lower::types::RuleRole;
    use ryo_relations::TermsService;
    use ryo_ryoql::{
        ParseService, QueryText, RuleText, RyoQlSyntaxService, query_module_catalog_try_new,
    };

    let load_svc = LoadService::<CountingBindEnv<_>>::new(
        ParseService::new(
            RyoQlSyntaxService::<TestEnv>::new(crate::cases::grammar(), Off),
            Off,
        ),
        real_lower_for_test(),
        ryo_operators::PrepareService::new(
            ryo_operators::KernelsService::new(
                &ryo_operators::OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    Off,
                ),
                ryo_operators::CompareService::new(ryo_operators::FunctionItems::all(), Off),
                ryo_symbols::factory::new(Off),
                Off,
            ),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        TermsService,
        ryo_symbols::factory::new(Off),
        Off,
    );
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty module catalog");
    let id0 = crate::cases::rule_id("r_local");
    let id1 = crate::cases::rule_id("r_sliced");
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
    let planned1 = crate::load::service::planned_rule(&loaded.programs, RuleOrdinal::from(1_u32))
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
    use ryo_plan::lower::types::{BindingSlice, WorkerRule};

    let programs = load_programs_with_sliced_rule();
    let ord0 = RuleOrdinal::from(0_u32);
    let ord1 = RuleOrdinal::from(1_u32);
    let b0 = BindingNumber(Count::from(0_usize));
    let b1 = BindingNumber(Count::from(1_usize));
    let prepare = CountingPrepare::default();
    let binder = BindService::<CountingBindEnv<_>>::new(
        real_lower_for_test(),
        prepare.clone(),
        CatalogService,
        ryo_symbols::factory::new(Off),
        Off,
    );
    let lang = sample_language();

    // Group 1 binds both ordinary rule0 and FileSlice rule1.
    let group1_workers = [
        ordinary_worker(ord0, b0),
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

    let mut w1 = ryo_symbols::factory::new(Off).seeded(crate::load::service::symbols(&programs));
    let mut w2 = ryo_symbols::factory::new(Off).seeded(crate::load::service::symbols(&programs));
    let mut w3 = ryo_symbols::factory::new(Off).seeded(crate::load::service::symbols(&programs));

    let bound1 = binder.bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &group1_workers,
            kind_words: &[],
        },
        &mut w1,
    );
    let bound2 = binder.bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &group2_workers,
            kind_words: &[],
        },
        &mut w2,
    );
    let bound3 = binder.bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &group1_workers,
            kind_words: &[],
        },
        &mut w3,
    );

    let _r1 = reads(&bound1, b1)
        .unwrap_or_else(|err| panic!("FileSlice rule1 must be accepted in claimed group: {err}"));
    let _r2 = reads(&bound2, b0)
        .unwrap_or_else(|err| panic!("FileSlice rule1 must be accepted in unclaimed group: {err}"));
    assert_eq!(
        *lock(&prepare.0),
        1_usize,
        "FileSlice shared plan must be prepared exactly once across all sibling groups"
    );
    assert!(
        std::ptr::eq(plan(&bound1), plan(&bound2)) && std::ptr::eq(plan(&bound1), plan(&bound3)),
        "all sibling language groups must Arc-share the exact same FileSlice PreparedProgram"
    );
    assert_eq!(
        ryo_operators::prepare::service::scope(plan(&bound2), emit(&bound2, b0).node),
        ryo_operators::StepScope::PerFile,
        "FileSlice binding must preserve PerFile step lifetime on sliced project steps"
    );

    // Dropping all BoundPrograms releases the weak cache so nothing leaks across queries.
    drop(bound1);
    drop(bound2);
    drop(bound3);
    let mut w4 = ryo_symbols::factory::new(Off).seeded(crate::load::service::symbols(&programs));
    let _rebuilt = binder.bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &group2_workers,
            kind_words: &[],
        },
        &mut w4,
    );
    assert_eq!(
        *lock(&prepare.0),
        2_usize,
        "dropping all BoundPrograms must release the weak cache entry"
    );
}
