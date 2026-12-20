//! Unit tests for catalog parsing, blank-rule skipping, pack grouping, and shape merging
//! exercised through the real production [`LoadServicePort`] wiring.
use super::interface::CatalogParseServicePort;
use super::types::RuleOrderEntry;
use crate::cases;
use crate::cases::MockLower;
use crate::cases::MockPrepare;
use crate::cases::SAMPLE_QUERY;
use crate::composition::LoadParts;
use crate::load::errors::RuleRefusal;
use crate::load::interface::LoadServicePort as _;
use crate::load::types::LoadRequest;
use crate::load::types::LoadedRules;
use crate::load::types::PackSource;
use crate::load::types::Parameter;
use crate::load::types::RuleSource;
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::ContextEntry;
use ryo_plan::lower::types::ContextObservation;
use ryo_plan::lower::types::ContextTable;
use ryo_plan::lower::types::ContextValue;
use ryo_plan::lower::types::ObservationProducer;
use ryo_plan::lower::types::PackPrograms;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleSource;
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;

use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_ryoql::parse::types::ParsedModules;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::RulePrograms;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::parse::types::SharedProgram;
use ryo_ryoql::parse::types::UnreadFragment;
use ryo_ryoql::parse::types::UnreadQuery;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

/// Construct a [`RuleSource`] with empty context.
fn rule_src<'a>(rule: &'a RuleId, text: &'a RuleText, ordinal: RuleOrdinal) -> RuleSource<'a> {
    RuleSource {
        rule,
        role: RuleRole::Emits,
        text,
        parameters: &[],
        observes: &[],
        ordinal,
        tables: &[],
    }
}

/// Parse [`SAMPLE_QUERY`] into a [`SharedProgram`] for mock responses.
fn sample_program() -> SharedProgram {
    SharedProgram::from(
        crate::graph::reader(Off)
            .read(QueryView::from(SAMPLE_QUERY))
            .unwrap_or_else(|err| panic!("{err}")),
    )
}

/// Recording [`Parse`] mock supporting module failures and queued rule answers.
#[derive(Clone)]
struct MockParse {
    /// Count of `ParseServicePort::modules` calls.
    module_calls: Arc<AtomicUsize>,
    /// Count of `ParseServicePort::rules` calls.
    rule_calls: Arc<AtomicUsize>,
    /// Optional forced module parse error.
    module_error: Arc<Mutex<Option<UnreadFragment>>>,
    /// Queued rule program answers.
    answers: Arc<Mutex<VecDeque<RuleProgram>>>,
    /// Fallback valid parsed program.
    default_program: SharedProgram,
}

impl MockParse {
    /// Create a fresh recording parser mock.
    fn new() -> Self {
        Self {
            module_calls: Arc::new(AtomicUsize::new(0)),
            rule_calls: Arc::new(AtomicUsize::new(0)),
            module_error: Arc::new(Mutex::new(None)),
            answers: Arc::new(Mutex::new(VecDeque::new())),
            default_program: sample_program(),
        }
    }
}

impl ParseServicePort for MockParse {
    fn modules(&self, _c: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment> {
        let _prev = self.module_calls.fetch_add(1, Ordering::Relaxed);
        if let Some(err) = cases::lock(&self.module_error).clone() {
            return Err(err);
        }
        Ok(ParsedModules::default())
    }
    fn rules(&self, rules: &[&RuleText]) -> RulePrograms {
        let _prev = self.rule_calls.fetch_add(1, Ordering::Relaxed);
        let mut queue = cases::lock(&self.answers);
        RulePrograms(
            rules
                .iter()
                .map(|_| {
                    queue
                        .pop_front()
                        .unwrap_or_else(|| RuleProgram::Parsed(self.default_program.clone()))
                })
                .collect(),
        )
    }
}

/// Captured packs forwarded into [`MockLower::lower`] alongside the returned [`LoadedRules`].
struct ParseCapture {
    /// Packs passed into `Lower::lower` (empty if `lower` was skipped).
    packs: Vec<PackPrograms>,
    /// Number of merged shapes passed to lowering.
    declarations: Vec<usize>,
    /// Full load result including refusals.
    loaded: LoadedRules,
}

/// Execute `request` through real [`LoadServicePort`] and capture the parsed packs forwarded to `Lower`.
fn run_parse(parse: &MockParse, request: LoadRequest<'_>) -> ParseCapture {
    let lower = MockLower::empty(crate::lower_fixture::real_lower());
    let service = crate::composition::load(LoadParts {
        parse: parse.clone(),
        lower: lower.clone(),
        prepare: crate::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            crate::composition::symbols(Off),
        ),
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .loader();
    let loaded = service.load(request);
    let packs = cases::lock(&lower.trace().packs)
        .first()
        .cloned()
        .unwrap_or_default();
    let declarations = cases::lock(&lower.trace().declaration_counts).clone();
    ParseCapture {
        packs,
        declarations,
        loaded,
    }
}

/// Build a [`QueryModuleCatalog`] containing one named fragment source.
fn single_module_catalog(name: &str, body: &str) -> QueryModuleCatalog {
    let src = QueryModuleSource::try_from(QueryModuleText {
        id: QueryView::from(name),
        text: QueryView::from(body),
    })
    .unwrap_or_else(|err| panic!("{err}"));
    QueryModuleCatalog::try_from(vec![src]).unwrap_or_else(|err| panic!("{err}"))
}

#[test]
fn each_module_is_parsed_once_per_session() {
    let parse = MockParse::new();
    let catalog = single_module_catalog("shared-frag", "let x = select * from \"function\";");
    let [id0, id1] = [cases::rule_id("rule-0"), cases::rule_id("rule-1")];
    let text = RuleText::Written("emit rows;".to_owned().into());
    let rules_a = [rule_src(&id0, &text, RuleOrdinal::from(0_u32))];
    let rules_b = [rule_src(&id1, &text, RuleOrdinal::from(1_u32))];
    let packs = [
        PackSource {
            modules: &catalog,
            rules: &rules_a,
        },
        PackSource {
            modules: &catalog,
            rules: &rules_b,
        },
    ];
    let parsed = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    assert_eq!(parse.module_calls.load(Ordering::Relaxed), 1);
    assert_eq!(parsed.packs.len(), 1);
    assert_eq!(parsed.packs[0].rules.len(), 2);
}

#[test]
fn a_blank_rule_never_reaches_the_compiler() {
    let parse = MockParse::new();
    let catalog = cases::empty_catalog();
    let id = cases::rule_id("missing-query");
    let ord = RuleOrdinal::from(4_u32);
    let rules = [rule_src(&id, &RuleText::Missing, ord)];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let parsed = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    assert_eq!(parse.rule_calls.load(Ordering::Relaxed), 0);
    assert!(parsed.packs.is_empty());
    assert!(parsed.loaded.refused.iter().any(|item| item.rule == ord));
}

#[test]
fn blank_rule_is_refused_before_any_compile() {
    let parse = MockParse::new();
    let catalog = cases::empty_catalog();
    let id = cases::rule_id("blank-query");
    let ord = RuleOrdinal::from(2_u32);
    let text = RuleText::Written("   \n\t  ".to_owned().into());
    let rules = [rule_src(&id, &text, ord)];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let parsed = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    assert_eq!(parse.rule_calls.load(Ordering::Relaxed), 0);
    assert!(parsed.packs.is_empty());
    assert_eq!(
        parsed
            .loaded
            .refused
            .iter()
            .find(|item| item.rule == ord)
            .map(|item| item.refusal.to_string())
            .as_deref(),
        Some("unplanned query query not read: no query")
    );
}

#[test]
fn load_handles_mixed_packs_and_shared_catalogs() {
    let parse = MockParse::new();
    let cat_a = cases::empty_catalog();
    let cat_b = single_module_catalog("extra", "let a = select * from \"function\";");
    let [id0, id1] = [cases::rule_id("r0"), cases::rule_id("r1")];
    let text = RuleText::Written("emit rows;".to_owned().into());
    let rules0 = [rule_src(&id0, &text, RuleOrdinal::from(0_u32))];
    let rules1 = [rule_src(&id1, &text, RuleOrdinal::from(1_u32))];
    let packs = [
        PackSource {
            modules: &cat_a,
            rules: &rules0,
        },
        PackSource {
            modules: &cat_b,
            rules: &rules1,
        },
    ];
    let parsed = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    assert_eq!(parsed.packs.len(), 2);
}

#[test]
fn two_rules_whose_plans_differ_only_in_a_bound_value_do_not_share_a_definition() {
    let parse = MockParse::new();
    let catalog = cases::empty_catalog();
    let [id0, id1] = [cases::rule_id("bound-a"), cases::rule_id("bound-b")];
    let text = RuleText::Written("emit rows;".to_owned().into());
    let p0 = [Parameter {
        name: ParameterName::from("limit".to_owned()),
        value: PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(1_i64))),
    }];
    let p1 = [Parameter {
        name: ParameterName::from("limit".to_owned()),
        value: PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(2_i64))),
    }];
    let mut r0 = rule_src(&id0, &text, RuleOrdinal::from(0_u32));
    r0.parameters = &p0;
    let mut r1 = rule_src(&id1, &text, RuleOrdinal::from(1_u32));
    r1.parameters = &p1;
    let rules = [r0, r1];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let parsed = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    let forwarded = &parsed.packs[0].rules;
    let key = ParameterName::from("limit".to_owned());
    assert_eq!(forwarded[0].context.parameters[&id0][&key], p0[0].value);
    assert_eq!(forwarded[1].context.parameters[&id1][&key], p1[0].value);
}

#[test]
fn a_sub_plan_two_rules_share_is_lowered_once() {
    let parse = MockParse::new();
    let catalog = cases::empty_catalog();
    let [id0, id1] = [cases::rule_id("share-0"), cases::rule_id("share-1")];
    let text = RuleText::Written("emit rows;".to_owned().into());
    let rules = [
        rule_src(&id0, &text, RuleOrdinal::from(0_u32)),
        rule_src(&id1, &text, RuleOrdinal::from(1_u32)),
    ];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let parsed = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    assert_eq!(parsed.packs.len(), 1);
    assert_eq!(parsed.packs[0].rules.len(), 2);
}

#[test]
fn one_lowering_per_catalog_group() {
    let parse = MockParse::new();
    cases::lock(&parse.answers).extend([
        RuleProgram::Parsed(sample_program()),
        RuleProgram::Unread(UnreadQuery::from("syntax fault".to_owned())),
        RuleProgram::Parsed(sample_program()),
        RuleProgram::Parsed(sample_program()),
    ]);
    let [ord0, ord_bad, ord1, ord_obs] = [10_u32, 20, 30, 40].map(RuleOrdinal::from);
    let [id0, id_bad, id1, id_obs] = [
        cases::rule_id("indep-0"),
        cases::rule_id("bad-parse"),
        cases::rule_id("indep-1"),
        cases::rule_id("observer"),
    ];
    let catalog = cases::empty_catalog();
    let text = RuleText::Written("emit rows;".to_owned().into());
    let tables = [ContextTable {
        relation: RelationName::from("ctx-tbl".to_owned()),
        columns: vec![ColumnName::from("val".to_owned())],
        entries: vec![ContextEntry(vec![ContextValue::from("x".to_owned())])],
    }];
    let obs = [ContextObservation {
        name: ObservationName::from("seen".to_owned()),
        columns: vec![ColumnName::from("file".to_owned())],
        producers: vec![ObservationProducer {
            rule: ord0,
            output: ObservationName::from("out".to_owned()),
        }],
    }];
    let mut obs_rule = rule_src(&id_obs, &text, ord_obs);
    obs_rule.tables = &tables;
    obs_rule.observes = &obs;
    let rules = [
        rule_src(&id0, &text, ord0),
        rule_src(&id_bad, &text, ord_bad),
        rule_src(&id1, &text, ord1),
        obs_rule,
    ];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let parsed = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    assert_eq!(parsed.packs.len(), 1);
    assert_eq!(parsed.packs[0].rules.len(), 3);
    assert_eq!(parsed.packs[0].rules[2].context.tables, tables);
    assert_eq!(parsed.packs[0].rules[2].context.observations, obs);
    assert!(
        parsed
            .loaded
            .refused
            .iter()
            .any(|item| item.rule == ord_bad)
    );
}

#[test]
fn lowering_receives_unique_nonconflicting_shapes() {
    let lang = cases::sample_language();
    let mut conflicting = lang.clone();
    conflicting.declares[0].shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("only".to_owned()),
        kind: CellKind::Number,
    }]);
    let id = cases::rule_id("shape-test");
    let text = RuleText::Written("emit rows;".to_owned().into());
    let rules = [rule_src(&id, &text, RuleOrdinal::from(0_u32))];
    let modules = cases::empty_catalog();
    let packs = [PackSource {
        modules: &modules,
        rules: &rules,
    }];
    for (languages, count) in [([lang.clone(), lang.clone()], 3), ([lang, conflicting], 2)] {
        let result = run_parse(
            &MockParse::new(),
            LoadRequest {
                packs: &packs,
                hosted: &[],
                languages: &languages,
            },
        );
        assert_eq!(result.declarations, [count]);
    }
}

#[test]
fn closure_runs_every_partition_and_empty_input_through_the_owner() {
    let parse = MockParse::new();
    let empty = run_parse(
        &parse,
        LoadRequest {
            packs: &[],
            hosted: &[],
            languages: &[],
        },
    );
    assert!(empty.packs.is_empty());
    assert_eq!(parse.module_calls.load(Ordering::Relaxed), 0);

    let bad_cat = single_module_catalog("broken-frag", "not valid syntax");
    let unread = ryo_ryoql::factory::new(crate::graph::reader(Off), Off)
        .modules(&bad_cat)
        .err()
        .unwrap_or_else(|| panic!("expected unread fragment"));
    *cases::lock(&parse.module_error) = Some(unread.clone());
    let id = cases::rule_id("mod-rule");
    let text = RuleText::Written("emit rows;".to_owned().into());
    let rules = [rule_src(&id, &text, RuleOrdinal::from(15_u32))];
    let packs = [PackSource {
        modules: &bad_cat,
        rules: &rules,
    }];
    let parsed_mod = run_parse(
        &parse,
        LoadRequest {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
    );
    assert!(matches!(
        parsed_mod
            .loaded
            .refused
            .iter()
            .find(|item| item.rule == RuleOrdinal::from(15_u32))
            .map(|item| &item.refusal),
        Some(RuleRefusal::Module(frag)) if frag.id == unread.id
    ));
}

#[test]
fn parse_packs_counts_blank_rules_only_as_inputs() {
    let kit = Recorder::default();
    let service = super::factory::new(MockParse::new(), kit.clone());
    let catalog = cases::empty_catalog();
    let id = cases::rule_id("blank");
    let ordinal = RuleOrdinal::from(0_u32);
    let rules = [rule_src(&id, &RuleText::Missing, ordinal)];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let parsed = service.parse_packs(&LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &[],
    });
    assert_eq!(parsed.order.len(), 1);
    assert_eq!(parsed.pre_refused.0.len(), 1);
    assert!(parsed.pre_refused.0.contains_key(&ordinal));
    let recorded = kit.snapshot().unwrap();
    let point = &recorded.threads[&std::thread::current().id()].points["programs.load.parse"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["rows_in"], 1);
    assert_eq!(point.counts["rows_out"], 0);
}
#[test]
fn keeps_blank_rule_order() {
    check(&super::factory::new(MockParse::new(), Off));
}
fn check(service: &impl CatalogParseServicePort) {
    let catalog = cases::empty_catalog();
    let id = cases::rule_id("blank");
    let rules = [rule_src(&id, &RuleText::Missing, RuleOrdinal::from(0_u32))];
    let packs = [PackSource {
        modules: &catalog,
        rules: &rules,
    }];
    let empty = LoadRequest {
        packs: &[],
        hosted: &[],
        languages: &[],
    };
    let request = LoadRequest {
        packs: &packs,
        ..empty
    };
    assert_eq!(
        service.parse_packs(&empty).order,
        Vec::<RuleOrderEntry>::new()
    );
    assert_eq!(
        service.parse_packs(&request).order,
        [RuleOrderEntry {
            ordinal: RuleOrdinal::from(0_u32),
            role: RuleRole::Emits
        }]
    );
}
