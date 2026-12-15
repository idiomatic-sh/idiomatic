//! Unit tests for dictionary seeding, own-plan preparation, bases, and refusal isolation
//! exercised through the real production [`LoadServicePort`] wiring.

use super::interface::AssemblyServicePort;
use crate::cases::{
    MockLower, MockPrepare, SAMPLE_QUERY, TestEnv, assert_refused_ordinals, base, catalog_rel,
    empty_catalog, local_rule, lock, make_plan, plan_rel, rule_id, simple_rule,
};
use crate::load::interface::LoadServicePort as _;
use crate::load::service::{absent_word, bases, emit, hosted, plan, symbols};
use crate::load::service_test::lower_fixture::prepared_with_refused_rules;
use crate::load::types::{LoadRequest, LoadedRules, PackSource, RuleRefusal, RuleSource};
use instrumentation::Off;
use ryo_operators::{
    HostedNumber, OperatorCall, OperatorFault, PlanNodeId, RowsArguments, RuleOrdinal, SharedRows,
    StepNumber,
};
use ryo_plan::{
    lower::errors::PlanError,
    lower::types::{
        PackAlias, Plan, PlanLoweringError, RelationSource, RuleRole, UnplannedLine, UnplannedPack,
        UnplannedRule, WrittenText,
    },
    partition::types::RuleCut,
};
use ryo_relations::{
    TermsService,
    catalog::types::Relation,
    description::types::{
        HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation,
    },
    terms::interface::{Term, Terms},
    terms::types::{AbsenceCause, DeclaredTerm, Symbol},
};
use ryo_ryoql::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
    RuleText, RyoQlSyntaxService,
};
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::types::{ColumnName, NameText};
use std::sync::atomic::Ordering;

/// Custom [`Terms`] mock returning explicit declared terms.
struct SampleTerms;
impl Terms for SampleTerms {
    fn symbol_meaning(&self, symbol: Symbol) -> ryo_relations::terms::types::SymbolMeaning {
        TermsService.symbol_meaning(symbol)
    }
    fn is_term(&self, symbol: Symbol) -> ryo_relations::terms::types::Wordness {
        TermsService.is_term(symbol)
    }
    fn term_symbol<T>(&self, term: T) -> Symbol
    where
        T: Term,
    {
        TermsService.term_symbol(term)
    }
    fn unknown_symbol(&self, reason: ryo_relations::terms::types::UnknownReason) -> Symbol {
        TermsService.unknown_symbol(reason)
    }
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm> {
        let term = |sym, text| DeclaredTerm {
            symbol: Symbol::from(sym),
            text: NameText::from(text),
        };
        [term(1_u32, "declared-alpha"), term(2_u32, "declared-beta")].into_iter()
    }
    fn reason_name(&self, cause: AbsenceCause) -> NameText<'static> {
        TermsService.reason_name(cause)
    }
}

/// Run real [`LoadServicePort::load`] with scripted `plan_data`, rule descriptors, `prepare`, and `hosted`.
fn load_with_specs(
    plan_data: Plan,
    specs: &[(RuleOrdinal, RuleRole, RuleText)],
    prepare: MockPrepare,
    hosted_decls: &[HostedRelation],
) -> LoadedRules {
    let loader = crate::factory::new(
        ryo_ryoql::factory::new(
            RyoQlSyntaxService::<TestEnv>::new(crate::cases::grammar(), Off),
            Off,
        ),
        MockLower::with_plan(
            crate::load::service_test::lower_fixture::real_lower(),
            plan_data,
        ),
        crate::load::service_test::lower_fixture::scripted_prepare(
            prepare,
            ryo_symbols::factory::new(Off),
        ),
        SampleTerms,
        ryo_relations::CatalogService,
        ryo_symbols::factory::new(Off),
        Off,
    );
    let catalog = empty_catalog();
    let ids: Vec<_> = specs
        .iter()
        .map(|(ord, _, _)| rule_id(&format!("rule-{}", u32::from(*ord))))
        .collect();
    let sources: Vec<RuleSource<'_>> = specs
        .iter()
        .zip(&ids)
        .map(|((ordinal, role, text), id)| RuleSource {
            rule: id,
            role: *role,
            text,
            parameters: &[],
            observes: &[],
            ordinal: *ordinal,
            tables: &[],
        })
        .collect();
    let packs = if sources.is_empty() {
        Vec::new()
    } else {
        vec![PackSource {
            modules: &catalog,
            rules: &sources,
        }]
    };
    loader.load(LoadRequest {
        packs: &packs,
        hosted: hosted_decls,
        languages: &[],
    })
}

/// Run real [`LoadServicePort::load`] for emitting `ordinals` with valid sample query texts.
fn load_emitting(
    plan_data: Plan,
    ordinals: &[RuleOrdinal],
    prepare: MockPrepare,
    hosted_decls: &[HostedRelation],
) -> LoadedRules {
    let specs: Vec<_> = ordinals
        .iter()
        .map(|&ord| {
            (
                ord,
                RuleRole::Emits,
                RuleText::Written(SAMPLE_QUERY.to_owned().into()),
            )
        })
        .collect();
    load_with_specs(plan_data, &specs, prepare, hosted_decls)
}

/// Build a located `PlanError::Admission` unplanned entry.
fn adm_unplanned(
    rule: RuleOrdinal,
    step: usize,
    source: &str,
    start: usize,
    end: usize,
) -> (UnplannedRule, Attribution, QuerySpan) {
    let span = QuerySpan {
        start: ByteOffset::from(start),
        end: ByteOffset::from(end),
    };
    let origin = Attribution::Located(QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from(source)),
        span,
        trace: QueryTrace::from(Vec::new()),
    });
    let reason = PlanError::Admission {
        step: StepNumber::from(step),
        origin: origin.clone(),
        span,
        fault: OperatorFault::LiteralRowWidth,
    };
    (UnplannedRule { rule, reason }, origin, span)
}

#[test]
fn seed_words_are_the_declared_words() {
    let empty = make_plan(Vec::new(), Vec::new(), Vec::new());
    let loaded = load_emitting(empty, &[], MockPrepare::default(), &[]).programs;
    let (dict, absent) = (symbols(&loaded), absent_word(&loaded));
    assert_eq!(TextBytes::from(&dict[absent]), TextBytes::from(&b""[..]));
    assert_ne!(
        ryo_symbols::lookup::interface::LookupServicePort::find(
            &ryo_symbols::factory::new(Off),
            dict,
            TextBytes::from(&b""[..])
        ),
        TextLookup::Found(absent)
    );
    for word in [&b"declared-alpha"[..], &b"declared-beta"[..]] {
        assert!(matches!(
            ryo_symbols::lookup::interface::LookupServicePort::find(
                &ryo_symbols::factory::new(Off),
                dict,
                TextBytes::from(word)
            ),
            TextLookup::Found(_)
        ));
    }
}

#[test]
fn load_seeds_ordinary_empty_links_and_terms() {
    let empty = make_plan(Vec::new(), Vec::new(), Vec::new());
    let loaded = load_emitting(empty, &[], MockPrepare::default(), &[]).programs;
    let dict = symbols(&loaded);
    for word in [
        &b""[..],
        &b"next-token"[..],
        &b"matching-delimiter"[..],
        &b"enclosing-delimiter"[..],
        &b"declared-alpha"[..],
        &b"declared-beta"[..],
    ] {
        assert!(matches!(
            ryo_symbols::lookup::interface::LookupServicePort::find(
                &ryo_symbols::factory::new(Off),
                dict,
                TextBytes::from(word)
            ),
            TextLookup::Found(_)
        ));
    }
}

#[test]
fn each_rule_keeps_its_load_time_plan() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let with_bases = local_rule(ord0, vec![base(0), base(1), base(0)], 0);
    let rows_op = OperatorCall::Rows(SharedRows::from(RowsArguments {
        columns: vec![ColumnName::from("file".to_owned())],
        rows: Vec::new(),
    }));
    let no_bases = local_rule(ord1, vec![rows_op], 0);
    let prepare = MockPrepare {
        intern_word: Some(WrittenText::from("own-plan-literal".to_owned())),
        ..MockPrepare::default()
    };
    let hosted_decls = [HostedRelation {
        name: HostRelationName::from("caller-host".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("file".to_owned()),
            kind: HostKind::File,
        }],
    }];
    let rel_host = plan_rel(
        "caller-host",
        RelationSource::Hosted(HostedNumber::from(0_u32)),
    );
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function), rel_host],
        vec![with_bases, no_bases],
        Vec::new(),
    );
    let loaded = load_emitting(plan_data, &[ord0, ord1], prepare, &hosted_decls);
    assert!(loaded.refused.is_empty());
    let _p = plan(&loaded.programs, ord0);
    assert!(matches!(
        ryo_symbols::lookup::interface::LookupServicePort::find(&ryo_symbols::factory::new(Off),symbols(&loaded.programs),TextBytes::from(&b"own-plan-literal"[..])),
        TextLookup::Found(id) if u64::from(u32::from(id)) < u64::from(ryo_symbols::lookup::types::TextCount::from(symbols(&loaded.programs)))
    ));
    assert_eq!(hosted(&loaded.programs, ord0), &[HostedNumber::from(0_u32)]);
    let bl = bases(&loaded.programs, ord0);
    assert_eq!(bl.len(), 3);
    let pair = |idx: usize| (bl[idx].name.as_ref(), bl[idx].node);
    assert_eq!(pair(0), ("function", PlanNodeId::from(0_u32)));
    assert_eq!(pair(1), ("caller-host", PlanNodeId::from(1_u32)));
    assert_eq!(pair(2), ("function", PlanNodeId::from(0_u32)));
    assert_eq!(bases(&loaded.programs, ord1), []);
}

#[test]
fn compiles_each_pattern_once() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let prepare = MockPrepare::default();
    let rules = vec![
        simple_rule(ord0, 0, RuleCut::FileLocal),
        simple_rule(ord1, 0, RuleCut::FileLocal),
    ];
    let plan_data = make_plan(vec![catalog_rel(Relation::Function)], rules, Vec::new());
    let loaded = load_emitting(plan_data, &[ord0, ord1], prepare.clone(), &[]);
    assert!(loaded.refused.is_empty() && prepare.calls.load(Ordering::Relaxed) == 1);
    assert!(std::ptr::eq(
        plan(&loaded.programs, ord0),
        plan(&loaded.programs, ord1)
    ));
    assert_eq!(
        (
            bases(&loaded.programs, ord0).len(),
            bases(&loaded.programs, ord1).len()
        ),
        (1, 1)
    );
}

#[test]
fn load_retains_unrun_operator_refusals() {
    let ord = RuleOrdinal::from(5_u32);
    let prepare = MockPrepare::default();
    lock(&prepare.answers).push_back(Err(OperatorFault::LiteralRowWidth));
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(ord, 0, RuleCut::FileLocal)],
        Vec::new(),
    );
    let loaded = load_emitting(plan_data, &[ord], prepare, &[]);
    assert_eq!(
        (
            loaded.refused.len(),
            loaded.refused[0].refusal.to_string().as_str()
        ),
        (1, "literal row width")
    );
}

#[test]
fn one_bad_rule_refuses_only_itself() {
    let [o_ok, o_err, o_proj, o_a, o_b] = [10_u32, 11, 12, 13, 14].map(RuleOrdinal::from);
    let (unp_a, orig_a, span_a) = adm_unplanned(o_a, 1, "frag-a", 1, 5);
    let (unp_b, orig_b, span_b) = adm_unplanned(o_b, 2, "frag-b", 20, 24);
    let prepare = MockPrepare::default();
    lock(&prepare.answers).push_back(Ok(prepared_with_refused_rules(&[
        RuleOrdinal::from(1_u32),
        RuleOrdinal::from(2_u32),
    ])));
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![
            simple_rule(o_ok, 0, RuleCut::FileLocal),
            simple_rule(o_err, 0, RuleCut::FileLocal),
            simple_rule(o_proj, 0, RuleCut::ProjectOnly),
        ],
        vec![unp_a, unp_b],
    );
    let loaded = load_emitting(plan_data, &[o_ok, o_err, o_proj, o_a, o_b], prepare, &[]);
    let refused_ords: Vec<RuleOrdinal> = loaded.refused.iter().map(|row| row.rule).collect();
    assert_refused_ordinals(&refused_ords, &[o_err, o_proj, o_a, o_b]);
    assert!(
        matches!(&loaded.refused[2].refusal, RuleRefusal::Plan(PlanError::Admission { step, origin, span, .. }) if *step == StepNumber::from(1_usize) && origin == &orig_a && *span == span_a)
    );
    assert!(
        matches!(&loaded.refused[3].refusal, RuleRefusal::Plan(PlanError::Admission { step, origin, span, .. }) if *step == StepNumber::from(2_usize) && origin == &orig_b && *span == span_b)
    );
    assert_eq!(bases(&loaded.programs, o_ok).len(), 1);
}

#[test]
fn observing_rule_reuses_producers() {
    let [o_ok, o_bad, o_obs] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let line = UnplannedLine {
        alias: PackAlias::from("producer 0".to_owned()),
        reason: PlanLoweringError::Unread(WrittenText::from("broken producer".to_owned())),
    };
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(o_ok, 0, RuleCut::FileLocal)],
        vec![UnplannedRule {
            rule: o_obs,
            reason: PlanError::UnplannedPack(UnplannedPack { lines: vec![line] }),
        }],
    );
    let specs = [
        (
            o_ok,
            RuleRole::Emits,
            RuleText::Written(SAMPLE_QUERY.to_owned().into()),
        ),
        (o_bad, RuleRole::Observed, RuleText::Missing),
        (
            o_obs,
            RuleRole::Emits,
            RuleText::Written(SAMPLE_QUERY.to_owned().into()),
        ),
    ];
    let loaded = load_with_specs(plan_data, &specs, MockPrepare::default(), &[]);
    assert_eq!((loaded.refused.len(), loaded.refused[0].rule), (1, o_obs));
    assert_eq!(
        loaded.refused[0].refusal.to_string(),
        "unplanned producer 0 query not read: broken producer"
    );
}

#[test]
fn load_preserves_request_order_of_refusals() {
    let [o_a, o_b, o_c] = [10_u32, 3, 7].map(RuleOrdinal::from);
    let plan_data = make_plan(
        Vec::new(),
        Vec::new(),
        vec![UnplannedRule {
            rule: o_c,
            reason: PlanError::MissingEmit,
        }],
    );
    let specs = [
        (
            o_a,
            RuleRole::Emits,
            RuleText::Written("not valid ryoql".to_owned().into()),
        ),
        (o_b, RuleRole::Emits, RuleText::Missing),
        (
            o_c,
            RuleRole::Emits,
            RuleText::Written(SAMPLE_QUERY.to_owned().into()),
        ),
    ];
    let loaded = load_with_specs(plan_data, &specs, MockPrepare::default(), &[]);
    let ordinals: Vec<RuleOrdinal> = loaded.refused.iter().map(|entry| entry.rule).collect();
    assert_refused_ordinals(&ordinals, &[o_a, o_b, o_c]);
}

#[test]
fn load_accepts_the_rules_it_can_lower_and_names_each_one_it_refuses() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let reason = PlanError::Unplanned(PlanLoweringError::UnknownStep(WrittenText::from(
        "missing".to_owned(),
    )));
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![simple_rule(ord0, 0, RuleCut::FileLocal)],
        vec![UnplannedRule { rule: ord1, reason }],
    );
    let loaded = load_emitting(plan_data, &[ord0, ord1], MockPrepare::default(), &[]);
    assert_eq!((loaded.refused.len(), loaded.refused[0].rule), (1, ord1));
    assert_eq!(
        loaded.refused[0].refusal.to_string(),
        "unplanned query unknown step missing"
    );
    assert_eq!(emit(&loaded.programs, ord0).step, StepNumber::from(0_usize));
}

#[test]
fn compact_plan_deduplicates_shared_steps_and_materializes_losslessly() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![
            simple_rule(ord0, 0, RuleCut::FileLocal),
            simple_rule(ord1, 0, RuleCut::FileLocal),
        ],
        Vec::new(),
    );
    let expected_steps = plan_data.rules[0].steps.clone();
    let compact = crate::load::types::CompactCatalog::from(plan_data);
    assert_eq!(
        compact.step_pool.len(),
        expected_steps.len(),
        "identical steps across rules must share one pooled OperatorCall"
    );
    let worker = ryo_plan::lower::types::WorkerRule {
        rule: ord1,
        given: Vec::new(),
        binding: ryo_plan::lower::types::BindingNumber(ryo_table::table::types::Count::from(
            0_usize,
        )),
        slice: ryo_plan::lower::types::BindingSlice::Ordinary,
    };
    let materialized = crate::load::service::materialize_plan_for_workers(&compact, &[worker]);
    assert_eq!(materialized.rules.len(), 1);
    assert_eq!(materialized.rules[0].rule, ord1);
    assert_eq!(materialized.rules[0].steps, expected_steps);
}

#[test]
fn build_reports_empty_lowering_and_assembly_once() {
    let kit = instrumentation::recording::Recorder::default();
    let owner = super::factory::new(
        MockLower::empty(crate::load::service_test::lower_fixture::real_lower()),
        crate::load::service_test::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            ryo_symbols::factory::new(kit.clone()),
        ),
        SampleTerms,
        ryo_symbols::factory::new(kit.clone()),
        crate::load::concepts::admission::factory::new(ryo_relations::CatalogService, kit.clone()),
        kit.clone(),
    );
    check_empty(&owner);
    let recording = kit.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    assert!(points["symbols.intern"].calls > 0);
    for name in ["programs.load.lower", "programs.load.assemble"] {
        assert_eq!(points[name].calls, 1);
        assert_eq!(points[name].counts["rows_in"], 0);
        assert_eq!(points[name].counts["rows_out"], 0);
    }
}

fn check_empty(service: &impl AssemblyServicePort) {
    let loaded = service.build(
        &LoadRequest {
            packs: &[],
            hosted: &[],
            languages: &[],
        },
        crate::load::concepts::catalog_parse::types::ParsedLoad {
            packs: Vec::new(),
            order: Vec::new(),
            pre_refused: std::collections::HashMap::new(),
        },
    );
    assert_eq!(loaded.refused.len(), 0);
}

#[test]
fn assembles_the_missing_emit_refusal() {
    check(&super::factory::new(
        MockLower::empty(crate::load::service_test::lower_fixture::real_lower()),
        crate::load::service_test::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            ryo_symbols::factory::new(Off),
        ),
        SampleTerms,
        ryo_symbols::factory::new(Off),
        crate::load::concepts::admission::factory::new(ryo_relations::CatalogService, Off),
        Off,
    ));
}
fn check(service: &impl AssemblyServicePort) {
    use crate::cases::ExpectedLoad;
    use crate::load::concepts::catalog_parse::types::{ParsedLoad, RuleOrderEntry};
    let ordinal = RuleOrdinal::from(17_u32);
    let request = LoadRequest {
        packs: &[],
        hosted: &[],
        languages: &[],
    };
    let empty = ParsedLoad {
        packs: Vec::new(),
        order: Vec::new(),
        pre_refused: std::collections::HashMap::new(),
    };
    let missing = ParsedLoad {
        packs: Vec::new(),
        order: vec![RuleOrderEntry {
            ordinal,
            role: RuleRole::Emits,
        }],
        pre_refused: std::collections::HashMap::new(),
    };
    assert_eq!(service.build(&request, empty), ExpectedLoad::Empty);
    assert_eq!(
        service.build(&request, missing),
        ExpectedLoad::MissingEmit(ordinal)
    );
}
