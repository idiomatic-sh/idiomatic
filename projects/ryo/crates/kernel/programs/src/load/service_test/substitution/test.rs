//! The injected components see the same attempts and the same recorder as the caller.
use crate::cases::{
    MockLower, MockPrepare, TestEnv, catalog_rel, grammar, load_pack, lock, make_plan, simple_rule,
};
use crate::load::{
    concepts::{
        admission::{self, interface::AdmissionServicePort, types::ClassifiedCandidates},
        assembly::{self, interface::AssemblyServicePort},
        catalog_parse::{
            self,
            interface::CatalogParseServicePort,
            types::{ParsedLoad, RuleOrderEntry},
        },
    },
    types::{
        Admission, CompactCatalog, CompactPlannedRule, LoadRequest, LoadedRules, RuleCoverage,
        RuleRefusal,
    },
};
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::recording::Recorder;
use ryo_operators::{HostedNumber, RuleOrdinal, StepScope};
use ryo_plan::{
    lower::types::{Plan, PlanEmit},
    partition::types::RuleCut,
};
use ryo_relations::{
    CatalogService, TermsService, catalog::types::Relation, description::types::HostedRelation,
};
use ryo_ryoql::RyoQlSyntaxService;
use std::{collections::HashMap, sync::Mutex};

/// A call observed at one of the injected ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Group catalog sources.
    Parse,
    /// Lower the resulting packs.
    Build,
    /// Classify the candidates for preparation.
    Classify,
    /// Determine a prepared rule's admission flags.
    Admit,
    /// Derive the negative reads of the plan.
    Coverage,
}

/// A second implementation of a port that reports calls to an independent observer.
struct Traced<'a, T> {
    /// Caller-owned ordered record.
    events: &'a Mutex<Vec<Stage>>,
    /// Real component processing each request.
    inner: T,
}

impl<T: CatalogParseServicePort> CatalogParseServicePort for Traced<'_, T> {
    fn parse_packs(&self, request: &LoadRequest<'_>) -> ParsedLoad {
        lock(self.events).push(Stage::Parse);
        self.inner.parse_packs(request)
    }
}
impl<T: AssemblyServicePort> AssemblyServicePort for Traced<'_, T> {
    fn build(&self, request: &LoadRequest<'_>, parsed: ParsedLoad) -> LoadedRules {
        lock(self.events).push(Stage::Build);
        self.inner.build(request, parsed)
    }
}
impl<T: AdmissionServicePort> AdmissionServicePort for Traced<'_, T> {
    fn classify_load_candidates(
        &self,
        plan: &Plan,
        order: &[RuleOrderEntry],
        pre_refused: &HashMap<RuleOrdinal, RuleRefusal>,
    ) -> ClassifiedCandidates {
        lock(self.events).push(Stage::Classify);
        self.inner
            .classify_load_candidates(plan, order, pre_refused)
    }
    fn compute_admission(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        referenced_hosts: &[HostedNumber],
        hosted: &[HostedRelation],
    ) -> Admission {
        lock(self.events).push(Stage::Admit);
        self.inner
            .compute_admission(catalog, planned, referenced_hosts, hosted)
    }
    fn compute_coverage(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        emit_info: &PlanEmit,
        scopes: &[StepScope],
    ) -> RuleCoverage {
        lock(self.events).push(Stage::Coverage);
        self.inner
            .compute_coverage(catalog, planned, emit_info, scopes)
    }
}

#[test]
fn injected_components_receive_every_attempt() {
    let kit = Recorder::default();
    let events = &Mutex::new(Vec::new());
    let ordinal = RuleOrdinal::from(18_u32);
    let plan = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(ordinal, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let parse = Traced {
        events,
        inner: catalog_parse::factory::new(
            ryo_ryoql::factory::new(
                RyoQlSyntaxService::<TestEnv>::new(grammar(), instrumentation::Off),
                kit.clone(),
            ),
            kit.clone(),
        ),
    };
    let admission = Traced {
        events,
        inner: admission::factory::new(CatalogService, kit.clone()),
    };
    let assembly = Traced {
        events,
        inner: assembly::factory::new(
            MockLower::with_plan(crate::lower_fixture::real_lower(), plan),
            crate::lower_fixture::scripted_prepare(
                MockPrepare::default(),
                ryo_symbols::factory::new(kit.clone()),
            ),
            TermsService,
            ryo_symbols::factory::new(kit.clone()),
            admission,
            kit.clone(),
        ),
    };
    let service = crate::load::factory::new(parse, assembly, kit.clone());
    super::super::check(&service);
    let answer = load_pack(&service, &["accepted"], &[ordinal], &[]);
    assert!(answer.refused.is_empty());
    assert_eq!(answer.programs.as_ref().admitted.len(), 1);
    assert_eq!(
        lock(events).as_slice(),
        [
            Stage::Parse,
            Stage::Build,
            Stage::Classify,
            Stage::Parse,
            Stage::Build,
            Stage::Classify,
            Stage::Parse,
            Stage::Build,
            Stage::Classify,
            Stage::Admit,
            Stage::Coverage,
        ]
    );
    let report = kit.snapshot().unwrap();
    let points = &report.threads[&std::thread::current().id()].points;
    for name in [
        "programs.load",
        "programs.load.parse",
        "programs.load.lower",
        "programs.load.assemble",
        "ryo_programs::load::concepts::admission::service::classify_load_candidates",
    ] {
        assert_eq!(points[name].calls, 3);
    }
}

#[test]
fn repeated_loads_reuse_the_selected_lowerer_and_preparer() {
    use crate::cases::ordinary_worker;
    use crate::lower_fixture::{real_lower, scripted_prepare};
    use instrumentation::Off;
    use ryo_operators::OperatorFault;
    use ryo_plan::lower::types::BindingNumber;
    use ryo_table::table::types::Count;
    use std::sync::atomic::Ordering;

    let rule = RuleOrdinal::from(12_u32);
    let plan = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(rule, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let logical = MockLower::empty(real_lower());
    let lower = MockLower::with_plan(logical.clone(), plan);
    let first = MockPrepare::default();
    lock(&first.answers).push_back(Err(OperatorFault::LiteralRowWidth));
    let next = MockPrepare::default();
    lock(&next.answers).push_back(Err(OperatorFault::SourceNotText));
    let dictionaries = ryo_symbols::factory::new(Off);
    let delegate = scripted_prepare(next.clone(), dictionaries.clone());
    let prepare = first.clone().bind(dictionaries.clone(), delegate);
    let loader = crate::factory::new(crate::selection::types::LoadParts {
        parse: ryo_ryoql::factory::new(RyoQlSyntaxService::<TestEnv>::new(grammar(), Off), Off),
        lower,
        prepare,
        terms: TermsService,
        catalog: CatalogService,
        dictionaries,
        instruments: Off,
    })
    .loader();

    for (fault, delegated) in [
        (OperatorFault::LiteralRowWidth, 0),
        (OperatorFault::SourceNotText, 1),
    ] {
        let report = load_pack(&loader, &["selected"], &[rule], &[]);
        assert_eq!(report.refused.len(), 1);
        assert_eq!(report.refused[0].rule, rule);
        assert!(
            matches!(&report.refused[0].refusal, RuleRefusal::Operator(found) if *found == fault)
        );
        assert_eq!(next.calls.load(Ordering::Relaxed), delegated);
    }

    let report = load_pack(&loader, &["selected"], &[rule], &[]);
    assert!(report.refused.is_empty());
    assert_eq!(report.programs.as_ref().admitted.len(), 1);
    assert_eq!(first.calls.load(Ordering::Relaxed), 3);
    assert_eq!(next.calls.load(Ordering::Relaxed), 2);
    let expected = ordinary_worker(rule, BindingNumber(Count::from(0_usize)));
    assert_eq!(*lock(&logical.trace().workers), vec![vec![expected]; 3]);
    assert!(lock(&logical.trace().packs).is_empty());
    assert_eq!(logical.trace().judgments.load(Ordering::Relaxed), 0);
}

#[test]
fn the_selected_normalizer_records_each_successful_load() {
    use instrumentation::Off;

    let selected = Recorder::default();
    let normalizer = ryo_plan::factory::new(&selected).canonical();
    let dictionaries = ryo_symbols::factory::new(Off);
    let service = crate::factory::new(crate::selection::types::LoadParts {
        parse: ryo_ryoql::factory::new(RyoQlSyntaxService::<TestEnv>::new(grammar(), Off), Off),
        lower: crate::lower_fixture::lower_with(normalizer),
        prepare: crate::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            dictionaries.clone(),
        ),
        terms: TermsService,
        catalog: CatalogService,
        dictionaries,
        instruments: Off,
    })
    .loader();
    for (rule, expected_calls) in [(RuleOrdinal::from(3_u32), 1), (RuleOrdinal::from(8_u32), 2)] {
        let answer = load_pack(&service, &["observed"], &[rule], &[]);
        assert!(answer.refused.is_empty(), "{:?}", answer.refused);
        assert!(answer.programs.as_ref().admitted_index.contains_key(&rule));
        let recorded = selected
            .snapshot()
            .expect("all selected spans closed after load");
        let calls: u64 = recorded
            .threads
            .values()
            .filter_map(|thread| {
                thread
                    .points
                    .get("ryo_plan::lower::concepts::canonical::service::normalize_select")
            })
            .map(|point| point.calls)
            .sum();
        assert_eq!(calls, expected_calls);
    }
}
