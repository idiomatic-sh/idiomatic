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
use instrumentation::recording::Recorder;
use ryo_operators::{HostedNumber, RuleOrdinal, StepScope};
use ryo_plan::{
    lower::types::{Plan, PlanEmit},
    partition::types::RuleCut,
};
use ryo_relations::{
    CatalogService, TermsService, catalog::types::Relation, description::types::HostedRelation,
};
use ryo_ryoql::{ParseService, RyoQlSyntaxService};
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
            ParseService::new(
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
            MockLower::with_plan(plan),
            MockPrepare::default().bind(ryo_symbols::factory::new(kit.clone())),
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
