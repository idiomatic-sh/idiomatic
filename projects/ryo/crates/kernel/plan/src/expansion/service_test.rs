//! Unit tests for expansion: operator vocabulary coverage and constant `rows` parameters.

use crate::cases::{
    check_query, lower_service, pack_rule, parse_modules, sample_kinds, single_pack,
};
use crate::lower::interface::Lower as _;
use crate::lower::types::{LowerRequest, PackPrograms, RuleContext, RuleId, WrittenText};
use ryo_operators::{
    ConstantEntry, ConstantEntryKey, LiteralText, OperatorCall, ParameterName, PlanConstant,
};
use std::collections::BTreeMap;

fn pack_with_param(
    rule_name: &str,
    source: &str,
    param: &str,
    value: PlanConstant,
) -> PackPrograms {
    let mut rule = pack_rule(0, rule_name, source);
    let rule_id = RuleId::try_from(WrittenText::from(rule_name.to_owned())).expect("rule id");
    let param_name = ParameterName::from(param.to_owned());
    rule.context = RuleContext {
        parameters: BTreeMap::from([(rule_id, BTreeMap::from([(param_name, value)]))]),
        tables: Vec::new(),
        observations: Vec::new(),
    };
    PackPrograms {
        rules: vec![rule],
        fragments: parse_modules(&[]),
    }
}

fn entry(key: &str, value: &str) -> ConstantEntry {
    ConstantEntry {
        key: ConstantEntryKey::from(key.to_owned()),
        value: PlanConstant::Text(LiteralText::from(value.to_owned())),
    }
}

type OpCase = (&'static str, fn(&OperatorCall) -> bool);

#[test]
fn every_supported_operation_lowers_with_expected_operator_and_arguments() {
    let service = lower_service();
    let kinds = sample_kinds();
    let queries: &[OpCase] = &[
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nemit a subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::Select(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet p = project(from=a, columns=[\"file\", \"span\"]);\nemit p subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::Project(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet b = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";\nlet u = union(left=a, right=b);\nemit u subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::Union(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet b = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";\nlet i = intersection(left=a, right=b);\nemit i subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::Intersection(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet b = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";\nlet j = antijoin(left=a, right=b, left-on=[\"file\"], right-on=[\"file\"]);\nemit j subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::Antijoin(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet ax = axis(from=a, relation=\"syntax-child\", direction=descendant, domain=\"syntax-tree\");\nlet r = select l.id, l.file, l.span from \"syntax-tree\" as l join ax as x on l.id = x.related;\nemit r subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::Axis(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet gc = group-count(from=a, keys=[\"file\"], count=\"n\");\nemit gc subject \"file\" key(\"file\");",
            |call| matches!(call, OperatorCall::GroupCount(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet sb = span-bounds(from=a, span=\"span\", start-output=\"lo\", end-output=\"hi\");\nlet gm = group-min(from=sb, keys=[\"file\"], order=\"lo\");\nemit gm subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::GroupMin(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet sb = span-bounds(from=a, span=\"span\", start-output=\"lo\", end-output=\"hi\");\nlet gx = group-max(from=sb, keys=[\"file\"], order=\"hi\");\nemit gx subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::GroupMax(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet sb = span-bounds(from=a, span=\"span\", start-output=\"lo\", end-output=\"hi\");\nlet ord = group-ordinal(from=sb, keys=[\"file\"], order=\"lo\", output=\"pos\");\nemit ord subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::GroupOrdinal(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet ex = extend(from=a, values={ next_lo = 1 });\nemit ex subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::Extend(_)),
        ),
        (
            "let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nlet sm = source-matches(from=a, span=\"span\", pattern=\"todo\", output=\"hit\");\nemit sm subject \"file\" key(\"span\");",
            |call| matches!(call, OperatorCall::SourceMatches(_)),
        ),
        (
            "let r = rows(from=[[\"x\", \"y\"]], columns=[\"k\", \"v\"]);\nemit r subject \"k\" key(\"v\");",
            |call| matches!(call, OperatorCall::Rows(_)),
        ),
    ];

    for (idx, &(source, predicate)) in queries.iter().enumerate() {
        let plan = service.lower(LowerRequest {
            packs: &[single_pack(&format!("op-{idx}"), source)],
            hosted: &[],
            declared: &[],
            kinds: &kinds,
        });
        assert!(
            plan.unplanned.is_empty(),
            "query #{idx} failed to lower: {:?}",
            plan.unplanned
        );
        assert!(
            plan.rules[0].steps.iter().any(predicate),
            "query #{idx} did not produce expected operator variant: {:?}",
            plan.rules[0].steps
        );
        let checked = check_query(source);
        let judged = service
            .judge(&checked, &kinds)
            .unwrap_or_else(|err| panic!("query #{idx} failed to judge: {err:?}"));
        assert!(
            !judged.headings.is_empty(),
            "query #{idx} must emit at least one heading"
        );
    }
}

#[test]
fn constant_rows_orders_keys_and_handles_empty_or_extra_keys() {
    let service = lower_service();
    let kinds = sample_kinds();
    let source = "\
param entries: list<table<string>>;
let r = rows(from=$entries, columns=[\"b\", \"a\"]);
emit r subject \"b\" key(\"a\");";

    // Reversed keys plus an ignored extra key `c`.
    let table_val = PlanConstant::List(vec![PlanConstant::Map(vec![
        entry("a", "1"),
        entry("b", "2"),
        entry("c", "ignored"),
    ])]);
    let plan = service.lower(LowerRequest {
        packs: &[pack_with_param("rows-order", source, "entries", table_val)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let rows_call = plan.rules[0]
        .steps
        .iter()
        .find_map(|call| {
            if let OperatorCall::Rows(args) = call {
                Some(ryo_operators::operator_catalog::service::arguments(args))
            } else {
                None
            }
        })
        .expect("Rows step");
    assert_eq!(rows_call.rows.len(), 1);
    assert_eq!(rows_call.rows[0].cells.len(), 2);
    assert_eq!(rows_call.rows[0].cells[0].as_ref(), "2");
    assert_eq!(rows_call.rows[0].cells[1].as_ref(), "1");

    // Empty list lowers to zero rows.
    let empty_plan = service.lower(LowerRequest {
        packs: &[pack_with_param(
            "rows-empty",
            source,
            "entries",
            PlanConstant::List(Vec::new()),
        )],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        empty_plan.unplanned.is_empty(),
        "{:?}",
        empty_plan.unplanned
    );
    let empty_rows = empty_plan.rules[0]
        .steps
        .iter()
        .find_map(|call| {
            if let OperatorCall::Rows(args) = call {
                Some(ryo_operators::operator_catalog::service::arguments(args))
            } else {
                None
            }
        })
        .expect("empty Rows step");
    assert_eq!(empty_rows.rows.len(), 0);
}

#[test]
fn constant_rows_refuses_missing_key_unbound_or_scalar() {
    let service = lower_service();
    let kinds = sample_kinds();
    let source = "\
param entries: list<table<string>>;
let r = rows(from=$entries, columns=[\"a\", \"z\"]);
emit r subject \"a\" key(\"z\");";

    // 1. Table missing key `z`.
    let missing_key = PlanConstant::List(vec![PlanConstant::Map(vec![
        entry("a", "1"),
        entry("b", "2"),
    ])]);
    let plan_missing = service.lower(LowerRequest {
        packs: &[pack_with_param(
            "rows-miss-key",
            source,
            "entries",
            missing_key,
        )],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert_eq!(plan_missing.unplanned.len(), 1);
    assert!(
        plan_missing.unplanned[0]
            .reason
            .to_string()
            .contains("rows")
            || plan_missing.unplanned[0].reason.to_string().contains('z'),
        "unexpected reason: {}",
        plan_missing.unplanned[0].reason
    );

    // 2. Unbound parameter.
    let plan_unbound = service.lower(LowerRequest {
        packs: &[single_pack("rows-unbound", source)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert_eq!(plan_unbound.unplanned.len(), 1);

    // 3. Scalar text bound instead of a list of tables.
    let plan_scalar = service.lower(LowerRequest {
        packs: &[pack_with_param(
            "rows-scalar",
            source,
            "entries",
            PlanConstant::Text(LiteralText::from(String::from("not-a-table"))),
        )],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert_eq!(plan_scalar.unplanned.len(), 1);
}

#[test]
fn expand_records_one_pack_and_preserves_the_ordinal_of_a_refused_root() {
    use crate::cases::{ALPHA_ROOT_QUERY, LogEvent, TestEventLog};
    use crate::expansion::interface::{Expand as _, ExpandRequest};
    use crate::expansion::service::calls;
    use crate::expansion::types::ExpandedFailure;
    use crate::lower::types::PlanLoweringError;
    use instrumentation::Off;
    use ryo_operators::OperatorCatalogService;
    use ryo_relations::CatalogService;
    let pack = PackPrograms {
        rules: vec![
            pack_rule(8, "broken", "let x = ;"),
            pack_rule(16, "known", ALPHA_ROOT_QUERY),
        ],
        fragments: parse_modules(&[]),
    };
    let log = TestEventLog::default();
    let service = crate::cases::expansion(
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        log.clone(),
    );
    let expanded = service.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let [accepted] = expanded.rules.as_slice() else {
        panic!("expected a single admitted root")
    };
    let [refused] = expanded.unplanned.as_slice() else {
        panic!("expected a single refusal")
    };
    assert_eq!(u32::from(accepted.ordinal), 16);
    assert_eq!(u32::from(refused.ordinal), 8);
    assert!(matches!(
        refused.failure,
        ExpandedFailure::Lowering(PlanLoweringError::Unread(_))
    ));
    assert_eq!(calls(&expanded.steps).len(), 2);
    let scope = "ryo_plan::expansion::concepts::state::service::prepare_rule_scope";
    let relation = "ryo_plan::expansion::concepts::relations::service::resolve_relation";
    let condition = "ryo_plan::expansion::concepts::filters::service::lower_select_condition";
    let outputs = "ryo_plan::expansion::concepts::pack::service::finish_written_program";
    assert_eq!(
        log.events(),
        vec![
            LogEvent::Enter("plan.expansion".to_owned()),
            LogEvent::Enter(scope.to_owned()),
            LogEvent::Leave {
                point: scope.to_owned(),
                counts: Vec::new()
            },
            LogEvent::Enter(relation.to_owned()),
            LogEvent::Leave {
                point: relation.to_owned(),
                counts: Vec::new()
            },
            LogEvent::Enter(condition.to_owned()),
            LogEvent::Leave {
                point: condition.to_owned(),
                counts: Vec::new()
            },
            LogEvent::Enter(outputs.to_owned()),
            LogEvent::Leave {
                point: outputs.to_owned(),
                counts: Vec::new()
            },
            LogEvent::Leave {
                point: "plan.expansion".to_owned(),
                counts: vec![("rows_in".to_owned(), 2), ("rows_out".to_owned(), 2)]
            },
        ]
    );
}

/// Observe actual capture decoding without changing the parser's result.
struct RecordingCaptures<P> {
    parser: P,
    calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl<P: crate::ParseCaptures> crate::ParseCaptures for RecordingCaptures<P> {
    fn take_capture_texts(
        &self,
        given: &mut crate::GivenArgs<'_>,
    ) -> Result<Vec<ryo_operators::CapturedText>, crate::PlanLoweringError> {
        let parsed = self.parser.take_capture_texts(given)?;
        let _previous = self
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(parsed)
    }
}

#[test]
fn expansion_uses_the_selected_capture_parser_for_source_matches() {
    use crate::cases::{TestEventLog, count_enters, count_leaves};
    use crate::expansion::service::calls;
    use crate::{
        ArgumentsService, Expand as _, ExpandRequest, ExpansionService, OperatorsService,
        ParsersService, TextOpsService,
    };
    use ryo_operators::{OperatorCatalogService, OperatorItems};
    use ryo_relations::CatalogService;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let pack = single_pack(
        "matches",
        r#"let a = select id, file, span from "syntax-tree" where kind = "alpha-root";
let sm = source-matches(from=a, span="span", pattern="(?P<name>todo)", output="hit", capture-texts={name:"matched"});
emit sm subject "file" key("span");"#,
    );
    let log = TestEventLog::default();
    let observed = Arc::new(AtomicUsize::new(0));
    let arguments = ArgumentsService::new(log.clone());
    let parsers = ParsersService::new(arguments.clone(), log.clone());
    let captures = RecordingCaptures {
        parser: parsers.clone(),
        calls: Arc::clone(&observed),
    };
    let text = TextOpsService::new(arguments.clone(), captures, log.clone());
    let builders = OperatorsService::new(arguments.clone(), parsers, text, log.clone());
    let catalog = OperatorCatalogService::new(OperatorItems::all(), log.clone());
    let service = ExpansionService::new(CatalogService, catalog, arguments, builders, log.clone());
    let expanded = service.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert!(expanded.unplanned.is_empty(), "{:?}", expanded.unplanned);
    let Some(OperatorCall::SourceMatches(result)) = calls(&expanded.steps).last() else {
        panic!("expected the source-matches call")
    };
    let [capture] = result.capture_texts.as_slice() else {
        panic!("expected one named capture")
    };
    assert_eq!(capture.group.as_ref(), "name");
    assert_eq!(capture.output.as_ref(), "matched");
    assert_eq!(observed.load(Ordering::Relaxed), 1);
    for point in [
        "ryo_plan::expansion::concepts::arguments::service::deduplicate_args",
        "ryo_plan::expansion::concepts::operators::service::build_operator_call",
        "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call",
    ] {
        assert_eq!(count_enters(&log.events(), point), 1, "{point}");
        assert_eq!(count_leaves(&log.events(), point), 1, "{point}");
    }
}
