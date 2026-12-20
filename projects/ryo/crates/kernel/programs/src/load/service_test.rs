//! Unit tests for `LoadServicePort` orchestration, `Programs` sharing, immutability, and points.
use super::concepts::admission;
use super::concepts::assembly;
use super::concepts::catalog_parse;
use super::interface::LoadServicePort;
use super::types::{LoadedRuleGroups, LoadedRules};
use crate::bind::types::BoundReadsView;
use crate::load::types::ProgramAbsentWordView;
use crate::load::types::ProgramAdmissionView;
use crate::load::types::ProgramBasesView;
use crate::load::types::ProgramCoverageView;
use crate::load::types::ProgramCutView;
use crate::load::types::ProgramEmitView;
use crate::load::types::ProgramHostedView;
use crate::load::types::ProgramParts;
use crate::load::types::ProgramPlanView;
use crate::load::types::ProgramSymbolsView;
use ryo_operators::prepare::types::PreparedNode;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleSource;
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;

use super::types::LoadRequest;
use super::types::PackSource;
use super::types::Programs;
use super::types::ProgramsPoint;
use super::types::RuleSource;
use crate::bind::interface::BindServicePort as _;
use crate::bind::types::BindLanguage;
use crate::bind::types::BindRequest;
use crate::cases;
use crate::cases::ExpectedLoad;
use crate::cases::MockLower;
use crate::cases::MockPrepare;
use crate::cases::SAMPLE_QUERY;
use crate::cases::base;
use crate::cases::catalog_rel;
use crate::composition::BindParts;
use crate::composition::LoadParts;
use crate::load::errors::RuleRefusal;
use crate::lower_fixture;
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use instrumentation::Off;
use instrumentation::OutcomeName;
use instrumentation::PointName;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::PlanRelation;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::ContextObservation;
use ryo_plan::lower::types::ObservationProducer;
use ryo_plan::lower::types::UnplannedRule;
use ryo_plan::partition::types::RuleCut;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::HostColumnName;
use ryo_relations::description::types::HostKind;
use ryo_relations::description::types::HostRelationName;
use ryo_relations::description::types::HostedColumn;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::RelationName;

use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextCount;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::ShapeColumn;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

mod substitution;

/// Recorded instrumentation event for `load_enters_its_points`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// Span entry.
    Enter(PointName),
    /// Span exit with reported counts.
    Leave(PointName, Vec<MeasurementCount>),
    /// Typed outcome recorded at a point.
    Outcome(PointName, OutcomeName),
}

/// Local [`Instruments`] recorder.
#[derive(Clone, Default)]
struct EventKit(Arc<Mutex<Vec<Event>>>);

impl Instruments for EventKit {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        cases::lock(&self.0).push(Event::Enter(point));
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        cases::lock(&self.0).push(Event::Leave(start, counts.to_vec()));
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        cases::lock(&self.0).push(Event::Outcome(point, outcome));
    }
}

/// Construct a [`LoadServicePort`] wired to `TestEnv` with explicit `lower` and `prepare`.
fn load_svc(lower: impl LowerServicePort, prepare: MockPrepare) -> impl LoadServicePort {
    let parse = ryo_ryoql::factory::new(crate::graph::reader(Off), Off);
    crate::composition::load(LoadParts {
        parse,
        lower,
        prepare: lower_fixture::scripted_prepare(prepare, crate::composition::symbols(Off)),
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .loader()
}

#[test]
fn programs_constructor_exposes_symbols_and_absent() {
    let mut dict = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let empty = crate::composition::symbols(Off).intern(&mut dict, TextBytes::from(&b""[..]));
    let absent = crate::composition::symbols(Off).reserve(&mut dict, TextBytes::from(&b""[..]));
    let frozen = InternServicePort::freeze(&crate::composition::symbols(Off), dict);
    let loaded = Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: Vec::new(),
        rules: Vec::new(),
    });
    assert_eq!(ProgramAbsentWordView::from(&loaded).0, absent);
    assert_eq!(
        ryo_symbols::lookup::interface::LookupServicePort::find(
            &crate::composition::symbols(Off),
            ProgramSymbolsView::from(&loaded).0,
            TextBytes::from(&b""[..])
        ),
        TextLookup::Found(empty)
    );
}

#[test]
fn succeeds() {
    let ord = RuleOrdinal::from(7_u32);
    let plan_data = cases::make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![cases::simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let lower = MockLower::with_plan(lower_fixture::real_lower(), plan_data);
    let svc = load_svc(lower.clone(), MockPrepare::default());
    assert!(
        cases::load_pack(&svc, &["named-rule"], &[ord], &[])
            .refused
            .is_empty()
    );
    assert_eq!(
        cases::lock(&lower.trace().packs)[0][0].rules[0].rule,
        cases::rule_id("named-rule")
    );
}

#[test]
fn distinct_rules_compile() {
    let ords = [RuleOrdinal::from(0_u32), RuleOrdinal::from(1_u32)];
    let rules = vec![
        cases::simple_rule(ords[0], 0, RuleCut::FileLocal),
        cases::simple_rule(ords[1], 0, RuleCut::FileLocal),
    ];
    let loaded = lower_fixture::load_plan(
        cases::make_plan(vec![catalog_rel(Relation::Function)], rules, Vec::new()),
        &ords,
        &[],
    );
    assert!(loaded.refused.is_empty());
    assert!(matches!(
        ProgramCutView::from((&loaded.programs, ords[0]))
            .0
            .expect("recorded program metadata"),
        RuleCut::FileLocal
    ));
    assert!(matches!(
        ProgramCutView::from((&loaded.programs, ords[1]))
            .0
            .expect("recorded program metadata"),
        RuleCut::FileLocal
    ));
}

#[test]
fn an_empty_request_is_prepared() {
    let lower = MockLower::empty(lower_fixture::real_lower());
    let svc = load_svc(lower.clone(), MockPrepare::default());
    let loaded = svc.load(LoadRequest {
        packs: &[],
        hosted: &[],
        languages: &[],
    });
    assert!(loaded.refused.is_empty() && cases::lock(&lower.trace().packs).is_empty());
    assert!(
        u64::from(TextCount::from(
            ProgramSymbolsView::from(&loaded.programs).0
        )) >= 4
    );
}

#[test]
fn lowerable_typed_fault_runs() {
    let ord = RuleOrdinal::from(0_u32);
    let plan_data = cases::make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![cases::simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let lower = MockLower::with_plan(lower_fixture::real_lower(), plan_data);
    let svc = load_svc(lower.clone(), MockPrepare::default());
    assert!(
        cases::load_pack(&svc, &["typed-fault"], &[ord], &[])
            .refused
            .is_empty()
    );
    assert_eq!(lower.trace().judgments.load(Ordering::Relaxed), 0);
}

#[test]
fn load_accepts_a_rule_set() {
    let ords = [0_u32, 1, 2].map(RuleOrdinal::from);
    let rules = ords
        .iter()
        .map(|&ord| cases::simple_rule(ord, 0, RuleCut::FileLocal))
        .collect();
    let plan_data = cases::make_plan(vec![catalog_rel(Relation::Function)], rules, Vec::new());
    assert!(
        lower_fixture::load_plan(plan_data, &ords, &[])
            .refused
            .is_empty()
    );
}

#[test]
fn programs_is_send_sync_and_shares() {
    fn assert_send_sync<T>()
    where
        T: Send + Sync,
    {
    }
    assert_send_sync::<Programs>();
    let svc = load_svc(
        MockLower::empty(lower_fixture::real_lower()),
        MockPrepare::default(),
    );
    let loaded = svc.load(LoadRequest {
        packs: &[],
        hosted: &[],
        languages: &[],
    });
    let cloned = loaded.programs.clone();
    assert!(std::ptr::eq(
        ProgramSymbolsView::from(&loaded.programs).0,
        ProgramSymbolsView::from(&cloned).0
    ));
    assert_eq!(
        ProgramAbsentWordView::from(&loaded.programs).0,
        ProgramAbsentWordView::from(&cloned).0
    );
}

#[test]
fn nothing_changes_after_load() {
    let ord = RuleOrdinal::from(0_u32);
    let plan_data = cases::make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![cases::simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let lower = MockLower::with_plan(lower_fixture::real_lower(), plan_data);
    let svc = load_svc(lower.clone(), MockPrepare::default());
    let loaded = cases::load_pack(&svc, &["immutable"], &[ord], &[]);
    let before = (
        TextCount::from(ProgramSymbolsView::from(&loaded.programs).0),
        ProgramAbsentWordView::from(&loaded.programs).0,
        *ProgramAdmissionView::from((&loaded.programs, ord))
            .0
            .expect("recorded program metadata"),
        ProgramBasesView::from((&loaded.programs, ord))
            .0
            .expect("recorded program metadata")
            .to_vec(),
    );
    let binder = crate::composition::bind(BindParts {
        lower,
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            crate::composition::symbols(Off),
        ),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .binder();
    let worker = [cases::ordinary_worker(
        ord,
        BindingNumber(Count::from(0_usize)),
    )];
    let lang = cases::sample_language();
    for language in [BindLanguage::Claimed(&lang), BindLanguage::Unclaimed] {
        let req = BindRequest {
            language,
            bindings: &worker,
            kind_words: &[],
        };
        let mut dict =
            crate::composition::symbols(Off).seeded(ProgramSymbolsView::from(&loaded.programs).0);
        let _bound = binder.bind(&loaded.programs, req, &mut dict);
    }
    assert_eq!(
        (
            TextCount::from(ProgramSymbolsView::from(&loaded.programs).0),
            ProgramAbsentWordView::from(&loaded.programs).0,
            *ProgramAdmissionView::from((&loaded.programs, ord))
                .0
                .expect("recorded program metadata")
        ),
        (before.0, before.1, before.2)
    );
    assert_eq!(
        ProgramBasesView::from((&loaded.programs, ord))
            .0
            .expect("recorded program metadata"),
        before.3.as_slice()
    );
    assert_eq!(
        ProgramCoverageView::from((&loaded.programs, ord, BindingSlice::Ordinary))
            .0
            .expect("recorded program metadata")
            .emit,
        StepScope::PerFile
    );
}

#[test]
fn load_enters_its_points() {
    let kit = EventKit::default();
    let [o0, o1, o2] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let lower = MockLower::with_plan(
        lower_fixture::real_lower(),
        cases::make_plan(
            vec![
                catalog_rel(Relation::Function),
                catalog_rel(Relation::PackageDependency),
            ],
            vec![
                cases::simple_rule(o0, 0, RuleCut::FileLocal),
                cases::simple_rule(o1, 1, RuleCut::FileLocal),
            ],
            vec![UnplannedRule {
                rule: o2,
                reason: PlanError::MissingEmit,
            }],
        ),
    );
    let prepare = MockPrepare::default();
    cases::lock(&prepare.answers).extend([
        Ok(PreparedProgram::default()),
        Ok(lower_fixture::prepared_with_refused_rule(
            RuleOrdinal::from(1_u32),
        )),
    ]);
    let dictionaries = crate::composition::symbols(kit.clone());
    let svc = crate::composition::load(LoadParts {
        parse: ryo_ryoql::factory::new(crate::graph::reader(Off), Off),
        lower: lower.clone(),
        prepare: lower_fixture::scripted_prepare(prepare.clone(), dictionaries.clone()),
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries: dictionaries.clone(),
        instruments: kit.clone(),
    })
    .loader();
    let loaded = cases::load_pack(&svc, &["r0", "r1", "r2"], &[o0, o1, o2], &[]);
    let lang = cases::sample_language();
    let workers = [
        cases::ordinary_worker(o0, BindingNumber(Count::from(0_usize))),
        cases::ordinary_worker(o1, BindingNumber(Count::from(1_usize))),
        cases::ordinary_worker(o0, BindingNumber(Count::from(2_usize))),
    ];
    let req = BindRequest {
        language: BindLanguage::Claimed(&lang),
        bindings: &workers,
        kind_words: &[],
    };
    let mut dict = dictionaries.seeded(ProgramSymbolsView::from(&loaded.programs).0);
    let _bound = crate::composition::bind(BindParts {
        lower,
        prepare: lower_fixture::scripted_prepare(prepare, dictionaries.clone()),
        catalog: crate::graph::relations(Off),
        dictionaries,
        instruments: kit.clone(),
    })
    .binder()
    .bind(&loaded.programs, req, &mut dict);
    assert_program_points(&cases::lock(&kit.0));
}

/// Check the worker’s complete load and bind event sequence.
fn assert_program_points(events: &[Event]) {
    for (pt, expected_count) in [
        (ProgramsPoint::Load, 1_usize),
        (ProgramsPoint::LoadParse, 1),
        (ProgramsPoint::LoadLower, 1),
        (ProgramsPoint::LoadAssemble, 1),
        (ProgramsPoint::Bind, 1),
        (ProgramsPoint::BindRule, 3),
    ] {
        let name: PointName = pt.into();
        assert_eq!(
            events
                .iter()
                .filter(|ev| *ev == &Event::Enter(name))
                .count(),
            expected_count
        );
        assert_eq!(
            events
                .iter()
                .filter(|ev| matches!(ev, Event::Leave(pt_name, _) if *pt_name == name))
                .count(),
            expected_count
        );
    }
    let mc = |name, value: u64| MeasurementCount {
        name: instrumentation::count_literal(name),
        value: value.into(),
    };
    assert!(events.contains(&Event::Leave(
        ProgramsPoint::Load.into(),
        vec![mc(b"rows_in", 3), mc(b"rows_out", 2)],
    )));
    let out = |pt: ProgramsPoint, outcome| {
        events
            .iter()
            .filter(|ev| *ev == &Event::Outcome(pt.into(), outcome))
            .count()
    };
    let (acc, ref_) = (
        instrumentation::outcome_literal(b"accepted"),
        instrumentation::outcome_literal(b"refused"),
    );
    assert_eq!(
        (
            out(ProgramsPoint::LoadAssemble, acc),
            out(ProgramsPoint::LoadAssemble, ref_)
        ),
        (2, 1)
    );
    assert_eq!(
        (
            out(ProgramsPoint::BindRule, acc),
            out(ProgramsPoint::BindRule, ref_)
        ),
        (1, 2)
    );
}

#[test]
fn keyless_join_loads() {
    let ord = RuleOrdinal::from(3_u32);
    let src = |step, alias: &str| SelectSource {
        step: StepNumber::from(step),
        alias: SourceAlias::Written(AliasName::from(alias.to_owned())),
    };
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![src(0_usize, "left"), src(1_usize, "right")],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let planned = cases::local_rule(ord, vec![base(0), base(1), select], 2);
    let prepare = MockPrepare::default();
    cases::lock(&prepare.answers).push_back(Ok(PreparedProgram::default()));
    let rels = vec![
        catalog_rel(Relation::Function),
        catalog_rel(Relation::Comment),
    ];
    let svc = load_svc(
        MockLower::with_plan(
            lower_fixture::real_lower(),
            cases::make_plan(rels, vec![planned], Vec::new()),
        ),
        prepare,
    );
    let loaded = cases::load_pack(&svc, &["keyless-join"], &[ord], &[]);
    assert!(loaded.refused.is_empty());
    assert_eq!(
        ProgramBasesView::from((&loaded.programs, ord))
            .0
            .expect("recorded program metadata")
            .len(),
        2
    );
    let _p = ProgramPlanView::from((&loaded.programs, ord))
        .0
        .expect("recorded program metadata");
}

#[test]
fn definition_of_65_columns_loads() {
    let ord = RuleOrdinal::from(8_u32);
    let cols: Vec<_> = (0_usize..65)
        .map(|col| ShapeColumn {
            name: ColumnName::from(format!("col_{col}")),
            kind: CellKind::Number,
        })
        .collect();
    let wide = PlanRelation {
        name: RelationName::from("wide-def".to_owned()),
        source: RelationSource::Declared,
        shape: Shape::from(cols),
    };
    let plan_data = cases::make_plan(
        vec![wide],
        vec![cases::simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let loaded = lower_fixture::load_plan(plan_data, &[ord], &[]);
    assert!(loaded.refused.is_empty());
    assert_eq!(
        ProgramBasesView::from((&loaded.programs, ord))
            .0
            .expect("recorded program metadata")[0]
            .name
            .as_ref(),
        "wide-def"
    );
}

#[test]
fn multi_rule_pack_preserves_pack_wide_relation_input_on_program_base() {
    let ord0 = RuleOrdinal::from(0_u32);
    let ord1 = RuleOrdinal::from(1_u32);
    let rels = vec![
        catalog_rel(Relation::SyntaxTree),
        catalog_rel(Relation::Reference),
        catalog_rel(Relation::ManifestDiagnostic),
    ];
    let join_two = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: SourceAlias::Written(AliasName::from("l".to_owned())),
            },
            SelectSource {
                step: StepNumber::from(1_usize),
                alias: SourceAlias::Written(AliasName::from("r".to_owned())),
            },
        ],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let rule0 = cases::local_rule(ord0, vec![base(0), base(1), join_two], 2);
    let rule1 = cases::simple_rule(ord1, 2, RuleCut::ProjectOnly);
    let plan_data = cases::make_plan(rels, vec![rule0, rule1], Vec::new());
    let loaded = lower_fixture::load_plan(plan_data, &[ord0, ord1], &[]);
    assert!(loaded.refused.is_empty());

    let bases0 = ProgramBasesView::from((&loaded.programs, ord0))
        .0
        .expect("recorded program metadata");
    assert_eq!(bases0.len(), 2);
    assert_eq!(bases0[0].input, RelationInput::from(0_u32));
    assert_eq!(bases0[1].input, RelationInput::from(1_u32));

    let bases1 = ProgramBasesView::from((&loaded.programs, ord1))
        .0
        .expect("recorded program metadata");
    assert_eq!(bases1.len(), 1);
    assert_eq!(bases1[0].name.as_ref(), "manifest-diagnostic");
    assert_eq!(
        bases1[0].input,
        RelationInput::from(2_u32),
        "ProjectOnly rule base must retain its pack-wide RelationInput(2), not local index 0"
    );
}

/// Build a real [`LoadServicePort`] whose `PrepareService` records events into `kit`.
fn real_load_svc(kit: EventKit) -> impl LoadServicePort {
    crate::composition::load(LoadParts {
        parse: ryo_ryoql::factory::new(crate::graph::reader(Off), Off),
        lower: lower_fixture::real_lower(),
        prepare: crate::prepare::preparation(crate::composition::symbols(Off), kit),
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .loader()
}

/// Extract `(prepare_call_count, total_prepared_nodes)` from recorded `EventKit` events.
fn recorded_prepare_nodes(kit: &EventKit) -> (usize, u64) {
    let events = cases::lock(&kit.0);
    let mut calls = 0_usize;
    let mut nodes = 0_u64;
    for ev in events.iter() {
        if let Event::Leave(point, counts) = ev
            && *point == instrumentation::point_literal(b"operators.prepare")
        {
            calls += 1;
            for count in counts {
                if count.name == instrumentation::count_literal(b"rows_out") {
                    nodes += u64::from(count.value);
                }
            }
        }
    }
    (calls, nodes)
}

#[test]
fn recorded_prepare_nodes_ignores_nested_work_and_counts_repeated_preparation() {
    let kit = EventKit::default();
    let rows = |total: u64| MeasurementCount {
        name: instrumentation::count_literal(b"rows_out"),
        value: total.into(),
    };
    let prepare = instrumentation::point_literal(b"operators.prepare");
    let outer = kit.enter(prepare);
    let nested = kit.enter(instrumentation::point_literal(
        b"ryo_operators::prepare::concepts::prefix::service::compile_program",
    ));
    kit.leave(nested, &[rows(20)]);
    kit.leave(outer, &[rows(5)]);
    assert_eq!(recorded_prepare_nodes(&kit), (1, 5));
    kit.leave(kit.enter(prepare), &[rows(7)]);
    assert_eq!(recorded_prepare_nodes(&kit), (2, 12));
}

/// Build a `QueryModuleCatalog` from `(name, source)` pairs.
fn build_catalog(modules: &[(&str, &str)]) -> QueryModuleCatalog {
    let docs: Vec<_> = modules
        .iter()
        .map(|(name, text)| {
            QueryModuleSource::try_from(QueryModuleText {
                id: QueryView::from(*name),
                text: QueryView::from(*text),
            })
            .unwrap_or_else(|err| panic!("module source {name}: {err}"))
        })
        .collect();
    QueryModuleCatalog::try_from(docs).unwrap_or_else(|err| panic!("catalog: {err}"))
}

#[test]
fn shared_prepared_program_deduplicates_fragment_nodes_across_rules() {
    let fragment = "\
output relation<file: file, span: span, name: string>;
let fns = select file, span, name from \"function\";
let non_empty = select file, span, name from fns where name != \"\";
let projected = select file, span, name from non_empty where name != \"_ignored\";
return projected;";
    let catalog = build_catalog(&[("shared-fns", fragment)]);
    let rule_queries = [
        "import shared from \"shared-fns\";\nlet base = shared();\nlet hits = select file, span from base where name = \"alpha\";\nemit hits subject \"file\" key(\"span\");",
        "import shared from \"shared-fns\";\nlet base = shared();\nlet hits = select file, span from base where name = \"beta\";\nemit hits subject \"file\" key(\"span\");",
        "import shared from \"shared-fns\";\nlet base = shared();\nlet hits = select span, file from base where name = \"gamma\";\nemit hits subject \"file\" key(\"span\");",
        "import shared from \"shared-fns\";\nlet base = shared();\nlet hits = select file, span from base where name = \"delta\";\nemit hits subject \"file\" key(\"span\");",
    ];
    let ids: Vec<_> = (0..rule_queries.len())
        .map(|idx| cases::rule_id(&format!("shared-{idx}")))
        .collect();
    let texts: Vec<_> = rule_queries
        .iter()
        .map(|src| RuleText::Written(QueryText::from((*src).to_owned())))
        .collect();
    let ordinals: Vec<_> = (0..rule_queries.len())
        .map(|idx| RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();

    let shared_kit = EventKit::default();
    let shared_svc = real_load_svc(shared_kit.clone());
    let rule_sources: Vec<RuleSource<'_>> = ids
        .iter()
        .zip(&texts)
        .zip(&ordinals)
        .map(|((rule, text), &ordinal)| RuleSource {
            rule,
            role: RuleRole::Emits,
            text,
            parameters: &[],
            observes: &[],
            ordinal,
            tables: &[],
        })
        .collect();
    let packs = [PackSource {
        modules: &catalog,
        rules: &rule_sources,
    }];
    let loaded = shared_svc.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &[],
    });
    assert!(loaded.refused.is_empty());

    let (shared_calls, shared_nodes) = recorded_prepare_nodes(&shared_kit);
    assert_eq!(shared_calls, 1, "entire pack prepares once into one graph");

    let mut sum_individual_nodes = 0_u64;
    for idx in 0..rule_queries.len() {
        let solo_kit = EventKit::default();
        let solo_svc = real_load_svc(solo_kit.clone());
        let solo_source = [RuleSource {
            rule: &ids[idx],
            role: RuleRole::Emits,
            text: &texts[idx],
            parameters: &[],
            observes: &[],
            ordinal: RuleOrdinal::from(0_u32),
            tables: &[],
        }];
        let solo_pack = [PackSource {
            modules: &catalog,
            rules: &solo_source,
        }];
        let solo = solo_svc.load(LoadRequest {
            packs: &solo_pack,
            hosted: &[],
            languages: &[],
        });
        assert!(solo.refused.is_empty());
        let (_, solo_nodes) = recorded_prepare_nodes(&solo_kit);
        sum_individual_nodes += solo_nodes;
    }

    assert!(
        shared_nodes < sum_individual_nodes,
        "shared prepared graph ({shared_nodes} nodes) must share fragment subplans vs sum of individual plans ({sum_individual_nodes} nodes)"
    );

    assert_shared_emit_shapes(&loaded.programs, &ordinals);
}

/// Verify each rule's projection and subject independently of the compiler's step numbering.
fn assert_shared_emit_shapes(programs: &Programs, ordinals: &[RuleOrdinal]) {
    let first_plan = ProgramPlanView::from((programs, ordinals[0]))
        .0
        .expect("recorded program metadata");
    let mut emit_nodes = Vec::new();
    for (index, &ord) in ordinals.iter().enumerate() {
        assert!(std::ptr::eq(
            first_plan,
            ProgramPlanView::from((programs, ord))
                .0
                .expect("recorded program metadata")
        ));
        let em = ProgramEmitView::from((programs, ord))
            .0
            .expect("recorded program metadata");
        let emit_node = PlanNodeId::from(u32::try_from(usize::from(em.step)).unwrap_or(u32::MAX));
        let shape = PreparedNode::from((first_plan, emit_node)).shape;
        let columns = shape
            .as_ref()
            .iter()
            .map(|column| (column.name.as_ref(), column.kind))
            .collect::<Vec<_>>();
        let file = ("file", CellKind::File);
        let span = ("span", CellKind::Span);
        let (expected_columns, subject) = if index == 2 {
            ([span, file], 1)
        } else {
            ([file, span], 0)
        };
        assert_eq!(columns, expected_columns);
        assert_eq!(u32::from(em.subject_column), subject);
        assert_eq!(em.subject.as_ref(), "file");
        assert_eq!(em.key.len(), 1);
        assert_eq!(em.key[0].as_ref(), "span");
        emit_nodes.push(emit_node);
    }
    emit_nodes.sort();
    emit_nodes.dedup();
    assert_eq!(
        emit_nodes.len(),
        ordinals.len(),
        "each distinct rule keeps its own emit node inside the shared PreparedProgram"
    );
}

/// Bind `ordinals` against [`sample_language`] using real lowering/preparation and verify every rule binds.
fn assert_real_bind_succeeds(loaded: &Programs, ordinals: &[RuleOrdinal]) {
    let binder = crate::composition::bind(BindParts {
        lower: lower_fixture::real_lower(),
        prepare: crate::prepare::preparation(crate::composition::symbols(Off), Off),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .binder();
    let lang = cases::sample_language();
    let workers: Vec<_> = ordinals
        .iter()
        .enumerate()
        .map(|(idx, &ord)| cases::ordinary_worker(ord, BindingNumber(Count::from(idx))))
        .collect();
    let mut dict = crate::composition::symbols(Off).seeded(ProgramSymbolsView::from(loaded).0);
    let bound = binder.bind(
        loaded,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &workers,
            kind_words: &[],
        },
        &mut dict,
    );
    let mut bound_count = 0_usize;
    for worker in &workers {
        let _read_inputs = BoundReadsView::from((&bound, worker.binding))
            .0
            .unwrap_or_else(|err| panic!("binding {:?} should succeed: {err:?}", worker.binding));
        bound_count += 1_usize;
    }
    assert_eq!(
        bound_count,
        workers.len(),
        "every requested binding must succeed"
    );
}

/// Construct a [`RuleSource`] with no parameters or tables.
fn simple_rule_source<'a>(
    id: &'a RuleId,
    role: RuleRole,
    text: &'a RuleText,
    observes: &'a [ContextObservation],
    ordinal: RuleOrdinal,
) -> RuleSource<'a> {
    RuleSource {
        rule: id,
        role,
        text,
        parameters: &[],
        observes,
        ordinal,
        tables: &[],
    }
}

fn shared_load([r_file, r_proj, r_split]: [RuleOrdinal; 3]) -> LoadedRules {
    let catalog = build_catalog(&[]);
    let hosted_decls = caller_allowlist();
    let texts = [
        "let fns = select file, span, name from \"function\";\nlet allowed = select name from \"caller-allowlist\";\nlet hits = select f.file as file, f.span as span from fns as f join allowed as a on f.name = a.name;\nemit hits subject \"file\" key(\"span\");",
        "let diags = select file, span from \"manifest-diagnostic\";\nemit diags subject \"file\" key(\"span\");",
        "let fns = select file, span, name from \"function\";\nlet deps = select package from \"package-dependency\";\nlet hits = select f.file as file, f.span as span from fns as f join deps as d on f.name = d.package;\nemit hits subject \"file\" key(\"span\");",
    ]
    .map(|src| RuleText::Written(QueryText::from(src.to_owned())));
    let ids = ["file-local", "project-only", "split-cross-file"].map(cases::rule_id);
    let sources = [
        simple_rule_source(&ids[0], RuleRole::Emits, &texts[0], &[], r_file),
        simple_rule_source(&ids[1], RuleRole::Emits, &texts[1], &[], r_proj),
        simple_rule_source(&ids[2], RuleRole::Emits, &texts[2], &[], r_split),
    ];
    let packs = [PackSource {
        modules: &catalog,
        rules: &sources,
    }];
    let kit = EventKit::default();
    let loaded = real_load_svc(kit.clone()).load(LoadRequest {
        packs: &packs,
        hosted: &hosted_decls,
        languages: &[],
    });
    assert!(loaded.refused.is_empty(), "refused: {:?}", loaded.refused);
    assert_eq!(recorded_prepare_nodes(&kit).0, 1);

    loaded
}

#[test]
fn shared_prepared_program_keeps_bases_hosted_coverage_and_cut_strictly_per_rule() {
    let [r_file, r_proj, r_split] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let loaded = shared_load([r_file, r_proj, r_split]);
    let shared_plan = ProgramPlanView::from((&loaded.programs, r_file))
        .0
        .expect("recorded program metadata");
    let project_plan = ProgramPlanView::from((&loaded.programs, r_proj))
        .0
        .expect("recorded program metadata");
    assert!(std::ptr::eq(shared_plan, project_plan));
    assert!(std::ptr::eq(
        shared_plan,
        ProgramPlanView::from((&loaded.programs, r_split))
            .0
            .expect("recorded program metadata")
    ));

    assert!(matches!(
        ProgramCutView::from((&loaded.programs, r_file))
            .0
            .expect("recorded program metadata"),
        RuleCut::FileLocal
    ));
    assert!(matches!(
        ProgramCutView::from((&loaded.programs, r_proj))
            .0
            .expect("recorded program metadata"),
        RuleCut::ProjectOnly
    ));
    let RuleCut::Split(split_cut) = ProgramCutView::from((&loaded.programs, r_split))
        .0
        .expect("recorded program metadata")
    else {
        panic!("expected split rule to keep RuleCut::Split");
    };
    assert_ne!(split_cut.crossing.as_slice(), []);
    for crossing in &split_cut.crossing {
        let node = PlanNodeId::from(u32::try_from(usize::from(crossing.step)).unwrap_or(u32::MAX));
        assert_eq!(
            PreparedNode::from((shared_plan, node)).shape,
            &crossing.shape
        );
    }

    let base_names = |ord| {
        let mut names: Vec<&str> = ProgramBasesView::from((&loaded.programs, ord))
            .0
            .expect("recorded program metadata")
            .iter()
            .map(|entry| entry.name.as_ref())
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(base_names(r_file), vec!["caller-allowlist", "function"]);
    assert_eq!(base_names(r_proj), vec!["manifest-diagnostic"]);
    assert_eq!(base_names(r_split), vec!["function", "package-dependency"]);
    assert_eq!(
        ProgramHostedView::from((&loaded.programs, r_file))
            .0
            .expect("recorded program metadata"),
        &[HostedNumber::from(0_u32)]
    );
    assert_eq!(
        ProgramHostedView::from((&loaded.programs, r_proj))
            .0
            .expect("recorded program metadata"),
        &[]
    );
    assert_eq!(
        ProgramHostedView::from((&loaded.programs, r_split))
            .0
            .expect("recorded program metadata"),
        &[]
    );

    assert_eq!(
        ProgramCoverageView::from((&loaded.programs, r_file, BindingSlice::Ordinary))
            .0
            .expect("recorded program metadata")
            .reads
            .as_ref(),
        &[RelationName::from("function".to_owned())]
    );
    assert_eq!(
        ProgramCoverageView::from((&loaded.programs, r_proj, BindingSlice::Ordinary))
            .0
            .expect("recorded program metadata")
            .reads
            .as_ref(),
        &[RelationName::from("manifest-diagnostic".to_owned())]
    );
    assert_eq!(
        ProgramCoverageView::from((&loaded.programs, r_split, BindingSlice::Ordinary))
            .0
            .expect("recorded program metadata")
            .reads
            .as_ref(),
        &[
            RelationName::from("function".to_owned()),
            RelationName::from("package-dependency".to_owned()),
        ]
    );

    assert_real_bind_succeeds(&loaded.programs, &[r_file, r_proj, r_split]);
}

#[test]
fn shared_prepared_program_preserves_observed_producer_consumer_and_split_rules() {
    let catalog = build_catalog(&[]);
    let texts = [
        "let fns = select file, span, name from \"function\";\nlet empty = select file, span from fns where name = \"__never__\";\nobserve fns as \"exported_fns\";\nemit empty subject \"file\" key(\"span\");",
        "let obs = select file, span, name from exported_fns;\nlet hits = select file, span from obs where name = \"target\";\nemit hits subject \"file\" key(\"span\");",
        "let fns = select file, span, name from \"function\";\nlet deps = select package from \"package-dependency\";\nlet hits = select f.file as file, f.span as span from fns as f join deps as d on f.name = d.package;\nemit hits subject \"file\" key(\"span\");",
    ]
    .map(|src| RuleText::Written(QueryText::from(src.to_owned())));
    let ids = [
        cases::rule_id("producer"),
        cases::rule_id("consumer"),
        cases::rule_id("split-peer"),
    ];
    let [r_prod, r_cons, r_split] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let observes = [ContextObservation {
        name: ObservationName::from("exported_fns".to_owned()),
        columns: vec![
            ColumnName::from("file".to_owned()),
            ColumnName::from("span".to_owned()),
            ColumnName::from("name".to_owned()),
        ],
        producers: vec![ObservationProducer {
            rule: r_prod,
            output: ObservationName::from("exported_fns".to_owned()),
        }],
    }];
    let sources = [
        simple_rule_source(&ids[0], RuleRole::Observed, &texts[0], &[], r_prod),
        simple_rule_source(&ids[1], RuleRole::Emits, &texts[1], &observes, r_cons),
        simple_rule_source(&ids[2], RuleRole::Emits, &texts[2], &[], r_split),
    ];
    let packs = [PackSource {
        modules: &catalog,
        rules: &sources,
    }];
    let kit = EventKit::default();
    let loaded = real_load_svc(kit.clone()).load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &[],
    });
    assert!(loaded.refused.is_empty(), "refused: {:?}", loaded.refused);
    assert_eq!(recorded_prepare_nodes(&kit).0, 1);

    let shared_plan = ProgramPlanView::from((&loaded.programs, r_cons))
        .0
        .expect("recorded program metadata");
    assert!(std::ptr::eq(
        shared_plan,
        ProgramPlanView::from((&loaded.programs, r_split))
            .0
            .expect("recorded program metadata")
    ));

    let cons_emit = ProgramEmitView::from((&loaded.programs, r_cons))
        .0
        .expect("recorded program metadata");
    let cons_node =
        PlanNodeId::from(u32::try_from(usize::from(cons_emit.step)).unwrap_or(u32::MAX));
    assert_eq!(
        PreparedNode::from((shared_plan, cons_node))
            .shape
            .as_ref()
            .len(),
        2
    );
    assert!(matches!(
        ProgramCutView::from((&loaded.programs, r_cons))
            .0
            .expect("recorded program metadata"),
        RuleCut::FileLocal
    ));
    let RuleCut::Split(split_cut) = ProgramCutView::from((&loaded.programs, r_split))
        .0
        .expect("recorded program metadata")
    else {
        panic!("expected split peer to keep RuleCut::Split");
    };
    assert_ne!(split_cut.crossing.as_slice(), []);

    assert_real_bind_succeeds(&loaded.programs, &[r_cons, r_split]);
}

#[test]
fn load_preserves_missing_emit_and_empty_results() {
    let parser = ryo_ryoql::factory::new(crate::graph::reader(Off), Off);
    let parse = catalog_parse::factory::new(parser, Off);
    let admit = admission::factory::new(crate::graph::relations(Off), Off);
    let assemble = assembly::factory::new(
        MockLower::empty(lower_fixture::real_lower()),
        ryo_operators::prepare::concepts::logical_program::factory::new(Off),
        lower_fixture::scripted_prepare(MockPrepare::default(), crate::composition::symbols(Off)),
        crate::graph::terms(Off),
        crate::composition::symbols(Off),
        admit,
        Off,
    );
    check(&super::factory::new(parse, assemble, Off));
}
fn check(service: &impl LoadServicePort) {
    let empty = LoadRequest {
        packs: &[],
        hosted: &[],
        languages: &[],
    };
    let ordinal = RuleOrdinal::from(17_u32);
    let id = cases::rule_id("missing");
    let text = RuleText::Written(SAMPLE_QUERY.to_owned().into());
    let rules = [simple_rule_source(
        &id,
        RuleRole::Emits,
        &text,
        &[],
        ordinal,
    )];
    let modules = cases::empty_catalog();
    let packs = [PackSource {
        modules: &modules,
        rules: &rules,
    }];
    let request = LoadRequest {
        packs: &packs,
        ..empty
    };
    assert_eq!(service.load(empty), ExpectedLoad::Empty);
    assert_eq!(service.load(request), ExpectedLoad::MissingEmit(ordinal));
}
#[test]
fn missing_emit_oracle_checks_the_ordinal_and_the_refusal_in_both_reports() {
    let subject = load_svc(
        MockLower::empty(lower_fixture::real_lower()),
        MockPrepare::default(),
    );
    let rule = RuleOrdinal::from(17_u32);
    let mut loaded = cases::load_pack(&subject, &["missing"], &[rule], &[]);
    assert_eq!(loaded, ExpectedLoad::MissingEmit(rule));
    assert_ne!(loaded, ExpectedLoad::MissingEmit(RuleOrdinal::from(18_u32)));
    assert_ne!(loaded, ExpectedLoad::Empty);

    // The public refusal and the program's private refusal map must agree.
    loaded.refused[0].refusal = RuleRefusal::NoEngineSchema;
    assert_ne!(loaded, ExpectedLoad::MissingEmit(rule));
    loaded.refused[0].refusal = RuleRefusal::Plan(PlanError::MissingEmit);
    let empty = cases::load_pack(&subject, &[], &[], &[]);
    loaded.programs = empty.programs;
    assert_ne!(loaded, ExpectedLoad::MissingEmit(rule));
}

/// A caller-supplied text relation available only to rules which reference it.
fn caller_allowlist() -> [HostedRelation; 1] {
    [HostedRelation {
        name: HostRelationName::from("caller-allowlist".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("name".to_owned()),
            kind: HostKind::Text,
        }],
    }]
}

#[test]
fn loaded_rule_groups_collects_ordered_load_results() {
    let groups = LoadedRuleGroups::default();
    assert!(groups.0.is_empty());
    let subject = load_svc(
        MockLower::empty(lower_fixture::real_lower()),
        MockPrepare::default(),
    );
    let loaded = cases::load_pack(&subject, &[], &[], &[]);
    let wrapped = LoadedRuleGroups(vec![loaded]);
    assert_eq!(wrapped.0.len(), 1);
}
