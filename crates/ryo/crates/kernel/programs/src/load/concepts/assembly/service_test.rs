//! Unit tests for dictionary seeding, own-plan preparation, bases, and refusal isolation.

use super::service::assemble_load;
use super::types::{AssembledLoad, OwnPlanBuild};
use crate::cases::{
    MockLower, MockPrepare, assert_refused_ordinals, base, catalog_rel, local_rule, lock,
    make_plan, plan_rel, prepared_with_refused_rule, simple_rule,
};
use crate::load::concepts::catalog_parse::types::{ParsedLoad, RuleOrderEntry};
use crate::load::service::{absent_word, bases, emit, hosted, plan, programs, symbols};
use crate::load::types::RuleRefusal;
use ryo_operators::{
    HostedNumber, OperatorCall, OperatorFault, PlanNodeId, Prepare as _, PreparedProgram,
    RowsArguments, RuleOrdinal, SharedRows, StepNumber,
};
use ryo_plan::{
    Lower as _, PackAlias, Plan, PlanError, PlanLoweringError, RelationSource, RuleCut, RuleRole,
    UnplannedLine, UnplannedPack, UnplannedRule, WrittenText,
};
use ryo_relations::{
    AbsenceCause, DeclaredTerm, HostColumnName, HostKind, HostRelationName, HostedColumn,
    HostedRelation, Relation, Symbol, Term, Terms, TermsService, WordBlock,
};
use ryo_ryoql::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
};
use ryo_symbols::{Lookup as _, TextBytes, TextLookup};
use ryo_table::{ColumnName, Count, NameText};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

/// Custom [`Terms`] mock returning explicit declared terms.
struct SampleTerms;
impl Terms for SampleTerms {
    fn symbol_meaning(&self, symbol: Symbol) -> ryo_relations::SymbolMeaning {
        TermsService.symbol_meaning(symbol)
    }
    fn is_term(&self, symbol: Symbol) -> ryo_relations::Wordness {
        TermsService.is_term(symbol)
    }
    fn term_symbol<T>(&self, term: T) -> Symbol
    where
        T: Term,
    {
        TermsService.term_symbol(term)
    }
    fn unknown_symbol(&self, reason: ryo_relations::UnknownReason) -> Symbol {
        TermsService.unknown_symbol(reason)
    }
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm> {
        let term = |sym, text| DeclaredTerm {
            symbol: Symbol::from(sym),
            text: NameText::from(text),
        };
        [term(1_u32, "declared-alpha"), term(2_u32, "declared-beta")].into_iter()
    }
    fn words_of(&self, block: WordBlock) -> Vec<NameText<'static>> {
        TermsService.words_of(block)
    }
    fn owner_of(&self, block: WordBlock) -> NameText<'static> {
        TermsService.owner_of(block)
    }
    fn reason_name(&self, cause: AbsenceCause) -> NameText<'static> {
        TermsService.reason_name(cause)
    }
}

/// Assemble `plan_data` for emitting `ordinals` with `pre_refused`, `prepare`, and `hosted`.
fn assemble(
    plan_data: Plan,
    ordinals: &[RuleOrdinal],
    pre_refused: HashMap<RuleOrdinal, RuleRefusal>,
    prepare: &MockPrepare,
    hosted_decls: &[HostedRelation],
) -> AssembledLoad {
    let order = ordinals
        .iter()
        .map(|&ordinal| RuleOrderEntry {
            ordinal,
            role: RuleRole::Emits,
        })
        .collect();
    let parsed = ParsedLoad {
        packs: Vec::new(),
        pre_refused,
        order,
        parsed_count: Count::from(ordinals.len()),
    };
    let lower = MockLower::empty();
    assemble_load(
        plan_data,
        &parsed,
        hosted_decls,
        SampleTerms.declared_terms(),
        &|plan, worker, dictionary| {
            lower.logical(plan, std::slice::from_ref(worker), |logical, nodes| {
                let prepared = prepare.prepare(logical, &[], dictionary);
                OwnPlanBuild { prepared, nodes }
            })
        },
    )
}

/// Assemble an empty load with default mocks.
fn assemble_empty() -> AssembledLoad {
    let empty = make_plan(Vec::new(), Vec::new(), Vec::new());
    assemble(empty, &[], HashMap::new(), &MockPrepare::default(), &[])
}

/// Build an unread refusal with `message`.
fn unread(message: &str) -> RuleRefusal {
    RuleRefusal::Plan(PlanError::Unplanned(PlanLoweringError::Unread(
        WrittenText::from(message.to_owned()),
    )))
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
    let asm = assemble_empty();
    let loaded = programs(asm.symbols, asm.absent, asm.catalogs, asm.entries);
    let (dict, absent) = (symbols(&loaded), absent_word(&loaded));
    assert_eq!(dict.text(absent), TextBytes::from(&b""[..]));
    assert_ne!(
        dict.find(TextBytes::from(&b""[..])),
        TextLookup::Found(absent)
    );
    for word in [&b"declared-alpha"[..], &b"declared-beta"[..]] {
        assert!(matches!(
            dict.find(TextBytes::from(word)),
            TextLookup::Found(_)
        ));
    }
}

#[test]
fn load_seeds_ordinary_empty_links_and_terms() {
    let asm = assemble_empty();
    for word in [
        &b""[..],
        &b"next-token"[..],
        &b"matching-delimiter"[..],
        &b"enclosing-delimiter"[..],
        &b"declared-alpha"[..],
        &b"declared-beta"[..],
    ] {
        assert!(matches!(
            asm.symbols.find(TextBytes::from(word)),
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
    let asm = assemble(
        plan_data,
        &[ord0, ord1],
        HashMap::new(),
        &prepare,
        &hosted_decls,
    );
    assert!(asm.refused.is_empty());
    let loaded = programs(asm.symbols, asm.absent, asm.catalogs, asm.entries);
    let _p = plan(&loaded, ord0);
    assert!(matches!(
        symbols(&loaded).find(TextBytes::from(&b"own-plan-literal"[..])),
        TextLookup::Found(id) if u64::from(u32::from(id)) < u64::from(symbols(&loaded).count())
    ));
    assert_eq!(hosted(&loaded, ord0), &[HostedNumber::from(0_u32)]);
    let bl = bases(&loaded, ord0);
    assert_eq!(bl.len(), 3);
    let pair = |idx: usize| (bl[idx].name.as_ref(), bl[idx].node);
    assert_eq!(pair(0), ("function", PlanNodeId::from(0_u32)));
    assert_eq!(pair(1), ("caller-host", PlanNodeId::from(1_u32)));
    assert_eq!(pair(2), ("function", PlanNodeId::from(0_u32)));
    assert_eq!(bases(&loaded, ord1), []);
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
    let asm = assemble(plan_data, &[ord0, ord1], HashMap::new(), &prepare, &[]);
    assert!(asm.refused.is_empty() && prepare.calls.load(Ordering::Relaxed) == 2);
    let loaded = programs(asm.symbols, asm.absent, asm.catalogs, asm.entries);
    assert_eq!(
        (bases(&loaded, ord0).len(), bases(&loaded, ord1).len()),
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
    let asm = assemble(plan_data, &[ord], HashMap::new(), &prepare, &[]);
    assert_eq!(
        (
            asm.refused.len(),
            asm.refused[0].refusal.to_string().as_str()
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
    lock(&prepare.answers).extend([
        Ok(PreparedProgram::default()),
        Err(OperatorFault::LiteralRowWidth),
        Ok(prepared_with_refused_rule(RuleOrdinal::from(0_u32))),
    ]);
    let plan_data = make_plan(
        vec![catalog_rel(Relation::Function)],
        vec![
            simple_rule(o_ok, 0, RuleCut::FileLocal),
            simple_rule(o_err, 0, RuleCut::FileLocal),
            simple_rule(o_proj, 0, RuleCut::ProjectOnly),
        ],
        vec![unp_a, unp_b],
    );
    let asm = assemble(
        plan_data,
        &[o_ok, o_err, o_proj, o_a, o_b],
        HashMap::new(),
        &prepare,
        &[],
    );
    let refused_ords: Vec<RuleOrdinal> = asm.refused.iter().map(|row| row.rule).collect();
    assert_refused_ordinals(&refused_ords, &[o_err, o_proj, o_a, o_b]);
    assert!(
        matches!(&asm.refused[2].refusal, RuleRefusal::Plan(PlanError::Admission { step, origin, span, .. }) if *step == StepNumber::from(1_usize) && origin == &orig_a && *span == span_a)
    );
    assert!(
        matches!(&asm.refused[3].refusal, RuleRefusal::Plan(PlanError::Admission { step, origin, span, .. }) if *step == StepNumber::from(2_usize) && origin == &orig_b && *span == span_b)
    );
    let loaded = programs(asm.symbols, asm.absent, asm.catalogs, asm.entries);
    assert_eq!(bases(&loaded, o_ok).len(), 1);
}

#[test]
fn observing_rule_reuses_producers() {
    let [o_ok, o_bad, o_obs] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let entry = |ordinal, role| RuleOrderEntry { ordinal, role };
    let parsed = ParsedLoad {
        packs: Vec::new(),
        pre_refused: HashMap::from([(o_bad, unread("broken producer"))]),
        order: vec![
            entry(o_ok, RuleRole::Emits),
            entry(o_bad, RuleRole::Observed),
            entry(o_obs, RuleRole::Emits),
        ],
        parsed_count: Count::from(2_usize),
    };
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
    let lower = MockLower::empty();
    let prepare = MockPrepare::default();
    let asm = assemble_load(
        plan_data,
        &parsed,
        &[],
        SampleTerms.declared_terms(),
        &|plan, worker, dictionary| {
            lower.logical(plan, std::slice::from_ref(worker), |logical, nodes| {
                let prepared = prepare.prepare(logical, &[], dictionary);
                OwnPlanBuild { prepared, nodes }
            })
        },
    );
    assert_eq!((asm.refused.len(), asm.refused[0].rule), (1, o_obs));
    assert_eq!(
        asm.refused[0].refusal.to_string(),
        "unplanned producer 0 query not read: broken producer"
    );
}

#[test]
fn load_preserves_request_order_of_refusals() {
    let [o_a, o_b, o_c] = [10_u32, 3, 7].map(RuleOrdinal::from);
    let pre = HashMap::from([(o_a, unread("bad first")), (o_b, unread("no query"))]);
    let plan_data = make_plan(
        Vec::new(),
        Vec::new(),
        vec![UnplannedRule {
            rule: o_c,
            reason: PlanError::MissingEmit,
        }],
    );
    let asm = assemble(
        plan_data,
        &[o_a, o_b, o_c],
        pre,
        &MockPrepare::default(),
        &[],
    );
    let ordinals: Vec<RuleOrdinal> = asm.refused.iter().map(|entry| entry.rule).collect();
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
    let asm = assemble(
        plan_data,
        &[ord0, ord1],
        HashMap::new(),
        &MockPrepare::default(),
        &[],
    );
    assert_eq!((asm.refused.len(), asm.refused[0].rule), (1, ord1));
    assert_eq!(
        asm.refused[0].refusal.to_string(),
        "unplanned query unknown step missing"
    );
    let loaded = programs(asm.symbols, asm.absent, asm.catalogs, asm.entries);
    assert_eq!(emit(&loaded, ord0).step, StepNumber::from(0_usize));
}
