//! The injected components see the same attempts and the same recorder as the caller.
use crate::cases::{MockLower, MockPrepare, TestEnv, catalog_rel, simple_rule};
use crate::load::concepts::admission::interface::AdmissionServicePort;
use crate::load::concepts::admission::types::ClassifiedCandidates;
use crate::load::concepts::assembly::interface::AssemblyServicePort;
use crate::load::concepts::catalog_parse::interface::CatalogParseServicePort;
use crate::load::concepts::catalog_parse::types::{ParsedLoad, RuleOrderEntry};
use crate::load::concepts::{admission, assembly, catalog_parse};
use crate::load::types::{
    Admission, CompactCatalog, CompactPlannedRule, LoadRequest, LoadedRules, RuleCoverage,
    RuleRefusal,
};
use crate::selection::interface::SelectionServicePort as _;
use crate::selection::types::LoadParts;
use crate::{cases, lower_fixture};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::{HostedNumber, OperatorFault, RuleOrdinal, StepScope};
use ryo_plan::lower::types::{BindingNumber, Plan, PlanEmit};
use ryo_plan::partition::types::RuleCut;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::{CatalogService, TermsService};
use ryo_ryoql::RyoQlSyntaxService;
use ryo_table::table::types::Count;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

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
        cases::lock(self.events).push(Stage::Parse);
        self.inner.parse_packs(request)
    }
}
impl<T: AssemblyServicePort> AssemblyServicePort for Traced<'_, T> {
    fn build(&self, request: &LoadRequest<'_>, parsed: ParsedLoad) -> LoadedRules {
        cases::lock(self.events).push(Stage::Build);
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
        cases::lock(self.events).push(Stage::Classify);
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
        cases::lock(self.events).push(Stage::Admit);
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
        cases::lock(self.events).push(Stage::Coverage);
        self.inner
            .compute_coverage(catalog, planned, emit_info, scopes)
    }
}

#[test]
fn injected_components_receive_every_attempt() {
    let kit = Recorder::default();
    let events = &Mutex::new(Vec::new());
    let ordinal = RuleOrdinal::from(18_u32);
    let plan = cases::make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(ordinal, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let parse = Traced {
        events,
        inner: catalog_parse::factory::new(
            ryo_ryoql::factory::new(
                RyoQlSyntaxService::<TestEnv>::new(cases::grammar(), Off),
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
            MockLower::with_plan(lower_fixture::real_lower(), plan),
            lower_fixture::scripted_prepare(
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
    let answer = cases::load_pack(&service, &["accepted"], &[ordinal], &[]);
    assert!(answer.refused.is_empty());
    assert_eq!(answer.programs.as_ref().admitted.len(), 1);
    assert_eq!(
        cases::lock(events).as_slice(),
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
    let rule = RuleOrdinal::from(12_u32);
    let plan = cases::make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(rule, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let logical = MockLower::empty(lower_fixture::real_lower());
    let lower = MockLower::with_plan(logical.clone(), plan);
    let first = MockPrepare::default();
    cases::lock(&first.answers).push_back(Err(OperatorFault::LiteralRowWidth));
    let next = MockPrepare::default();
    cases::lock(&next.answers).push_back(Err(OperatorFault::SourceNotText));
    let dictionaries = ryo_symbols::factory::new(Off);
    let delegate = lower_fixture::scripted_prepare(next.clone(), dictionaries.clone());
    let prepare = first.clone().bind(dictionaries.clone(), delegate);
    let loader = crate::factory::new(LoadParts {
        parse: ryo_ryoql::factory::new(
            RyoQlSyntaxService::<TestEnv>::new(cases::grammar(), Off),
            Off,
        ),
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
        let report = cases::load_pack(&loader, &["selected"], &[rule], &[]);
        assert_eq!(report.refused.len(), 1);
        assert_eq!(report.refused[0].rule, rule);
        assert!(
            matches!(&report.refused[0].refusal, RuleRefusal::Operator(found) if *found == fault)
        );
        assert_eq!(next.calls.load(Ordering::Relaxed), delegated);
    }

    let report = cases::load_pack(&loader, &["selected"], &[rule], &[]);
    assert!(report.refused.is_empty());
    assert_eq!(report.programs.as_ref().admitted.len(), 1);
    assert_eq!(first.calls.load(Ordering::Relaxed), 3);
    assert_eq!(next.calls.load(Ordering::Relaxed), 2);
    let expected = cases::ordinary_worker(rule, BindingNumber(Count::from(0_usize)));
    assert_eq!(
        *cases::lock(&logical.trace().workers),
        vec![vec![expected]; 3]
    );
    assert!(cases::lock(&logical.trace().packs).is_empty());
    assert_eq!(logical.trace().judgments.load(Ordering::Relaxed), 0);
}

#[test]
fn the_selected_normalizer_records_each_successful_load() {
    let selected = Recorder::default();
    let normalizer = ryo_plan::factory::new(&selected).canonical();
    let dictionaries = ryo_symbols::factory::new(Off);
    let service = crate::factory::new(LoadParts {
        parse: ryo_ryoql::factory::new(
            RyoQlSyntaxService::<TestEnv>::new(cases::grammar(), Off),
            Off,
        ),
        lower: lower_fixture::lower_with(normalizer),
        prepare: lower_fixture::scripted_prepare(MockPrepare::default(), dictionaries.clone()),
        terms: TermsService,
        catalog: CatalogService,
        dictionaries,
        instruments: Off,
    })
    .loader();
    for (rule, expected_calls) in [(RuleOrdinal::from(3_u32), 1), (RuleOrdinal::from(8_u32), 2)] {
        let answer = cases::load_pack(&service, &["observed"], &[rule], &[]);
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
