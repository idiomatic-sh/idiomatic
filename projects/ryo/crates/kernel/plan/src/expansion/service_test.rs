//! Unit tests for expansion: operator vocabulary coverage and constant `rows` parameters.

use super::concepts::{fragment_statements, join, pack, relations, select_conditions, state};
use super::interface::ExpansionParts;
use crate::arguments::interface::ArgumentsServicePort;
use crate::arguments::types::{ArgKeyRef, GivenArgPresence, GivenArgs};
use crate::captures::interface::CapturesServicePort;
use crate::cases;
use crate::cases::{ALPHA_ROOT_QUERY, LogEvent, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort};
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::schema::RuleId;
use crate::lower::types::DeclaredShape;
use crate::lower::types::LowerRequest;
use crate::lower::types::PackPrograms;
use crate::lower::types::RuleContext;
use crate::parsers::interface::ParsersServicePort;
use instrumentation::{Instruments as _, Off};
use ryo_operators::compare::types::ConstantEntry;
use ryo_operators::compare::types::ConstantEntryKey;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::AsOfBound;
use ryo_operators::operands::types::CaptureSeparator;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::OptionalColumn;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operator_catalog::types::EdgeArguments;
use ryo_operators::operator_catalog::types::GroupOrderArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;

use crate::arguments::types::ColumnNames;
use crate::arguments::types::LiteralTexts;
use crate::captures::types::CapturedTexts;
use crate::parsers::types::ConstantRows;
use crate::parsers::types::ExtendedValues;
use crate::parsers::types::OrderComparisons;
use crate::parsers::types::OutputColumns;
use ryo_relations::description::types::RelationName;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;
use std::collections::BTreeMap;

fn pack_with_param(
    rule_name: &str,
    source: &str,
    param: &str,
    value: PlanConstant,
) -> PackPrograms {
    let mut rule = lower_fixture::pack_rule(0, rule_name, source);
    let rule_id = RuleId::try_from(WrittenText::from(rule_name.to_owned())).expect("rule id");
    let param_name = ParameterName::from(param.to_owned());
    rule.context = RuleContext {
        parameters: BTreeMap::from([(rule_id, BTreeMap::from([(param_name, value)]))]),
        tables: Vec::new(),
        observations: Vec::new(),
    };
    PackPrograms {
        rules: vec![rule],
        fragments: lower_fixture::parse_modules(&[]),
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
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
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
            packs: &[lower_fixture::single_pack(&format!("op-{idx}"), source)],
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
        let checked = cases::check_query(source);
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
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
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
                Some(args.as_ref())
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
                Some(args.as_ref())
            } else {
                None
            }
        })
        .expect("empty Rows step");
    assert_eq!(empty_rows.rows.len(), 0);
}

#[test]
fn constant_rows_refuses_missing_key_unbound_or_scalar() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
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
        packs: &[lower_fixture::single_pack("rows-unbound", source)],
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
    let pack = PackPrograms {
        rules: vec![
            lower_fixture::pack_rule(8, "broken", "let x = ;"),
            lower_fixture::pack_rule(16, "known", ALPHA_ROOT_QUERY),
        ],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let log = TestEventLog::default();
    let service = setup::expansion(setup::relations(Off), setup::operators(Off), log.clone());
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
    assert_eq!(expanded.steps[..].len(), 2);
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

/// Record the argument operations reached by the real builders.
#[derive(Clone)]
struct Observed<T> {
    inner: T,
    log: TestEventLog,
}

impl<T: ArgumentsServicePort> ArgumentsServicePort for Observed<T> {
    fn arg_err(&self, given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> PlanLoweringError {
        self.inner.arg_err(given, name)
    }
    fn has_arg(&self, given: &GivenArgs<'_>, name: ArgKeyRef<'_>) -> GivenArgPresence {
        self.inner.has_arg(given, name)
    }
    fn take_step(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<StepNumber, PlanLoweringError> {
        self.log.measure("fixture.take_step".into(), || {
            self.inner.take_step(given, name)
        })
    }
    fn take_constant(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<PlanConstant, PlanLoweringError> {
        self.log.measure("fixture.take_constant".into(), || {
            self.inner.take_constant(given, name)
        })
    }
    fn require_text(
        &self,
        given: &GivenArgs<'_>,
        name: ArgKeyRef<'_>,
        constant: PlanConstant,
    ) -> Result<LiteralText, PlanLoweringError> {
        self.inner.require_text(given, name, constant)
    }
    fn take_text(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<LiteralText, PlanLoweringError> {
        self.inner.take_text(given, name)
    }
    fn take_capture_separator(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<CaptureSeparator, PlanLoweringError> {
        self.inner.take_capture_separator(given, name)
    }
    fn take_column(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<ColumnName, PlanLoweringError> {
        self.inner.take_column(given, name)
    }
    fn take_optional_column(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<OptionalColumn, PlanLoweringError> {
        self.inner.take_optional_column(given, name)
    }
    fn take_texts(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<LiteralTexts, PlanLoweringError> {
        self.inner.take_texts(given, name)
    }
    fn take_columns(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<ColumnNames, PlanLoweringError> {
        self.log.measure("fixture.take_columns".into(), || {
            self.inner.take_columns(given, name)
        })
    }
    fn take_whole(
        &self,
        given: &mut GivenArgs<'_>,
        name: ArgKeyRef<'_>,
    ) -> Result<WholeNumber, PlanLoweringError> {
        self.inner.take_whole(given, name)
    }
}

impl<T: ParsersServicePort> ParsersServicePort for Observed<T> {
    fn take_direction(&self, given: &mut GivenArgs<'_>) -> Result<Direction, PlanLoweringError> {
        self.inner.take_direction(given)
    }
    fn take_bound(&self, given: &mut GivenArgs<'_>) -> Result<AsOfBound, PlanLoweringError> {
        self.inner.take_bound(given)
    }
    fn take_output_columns(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OutputColumns, PlanLoweringError> {
        self.inner.take_output_columns(given)
    }
    fn take_extended_values(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<ExtendedValues, PlanLoweringError> {
        self.inner.take_extended_values(given)
    }
    fn take_constant_rows(
        &self,
        given: &mut GivenArgs<'_>,
        columns: &[ColumnName],
    ) -> Result<ConstantRows, PlanLoweringError> {
        self.log.measure("fixture.take_constant_rows".into(), || {
            self.inner.take_constant_rows(given, columns)
        })
    }
    fn take_edges(&self, given: &mut GivenArgs<'_>) -> Result<EdgeArguments, PlanLoweringError> {
        self.inner.take_edges(given)
    }
    fn take_group_order(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<GroupOrderArguments, PlanLoweringError> {
        self.inner.take_group_order(given)
    }
    fn take_order_by(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OrderComparisons, PlanLoweringError> {
        self.inner.take_order_by(given)
    }
}

impl<T: CapturesServicePort> CapturesServicePort for Observed<T> {
    fn take_capture_texts(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<CapturedTexts, PlanLoweringError> {
        self.log.measure("fixture.take_capture_texts".into(), || {
            self.inner.take_capture_texts(given)
        })
    }
}

#[test]
fn expansion_uses_the_selected_capture_parser_for_source_matches() {
    let pack = lower_fixture::single_pack(
        "matches",
        r#"let a = select id, file, span from "syntax-tree" where kind = "alpha-root";
let sm = source-matches(from=a, span="span", pattern="(?P<name>todo)", output="hit", capture-texts={name:"matched"});
emit sm subject "file" key("span");"#,
    );
    let log = TestEventLog::default();
    let arguments = ryo_plan::arguments::factory::new(log.clone());
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), log.clone());
    let captures = Observed {
        inner: parsers.clone(),
        log: log.clone(),
    };
    let text = ryo_plan::text_ops::factory::new(
        Observed {
            inner: arguments.clone(),
            log: log.clone(),
        },
        captures,
        log.clone(),
    );
    let builders = ryo_plan::operators::factory::new(arguments.clone(), parsers, text, log.clone());
    let catalog = setup::operators(log.clone());
    let service = setup::expand(
        setup::relations(Off),
        catalog,
        arguments,
        builders,
        log.clone(),
    );
    let expanded = service.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert!(expanded.unplanned.is_empty(), "{:?}", expanded.unplanned);
    let Some(OperatorCall::SourceMatches(result)) = expanded.steps[..].last() else {
        panic!("expected the source-matches call")
    };
    let [capture] = result.capture_texts.as_slice() else {
        panic!("expected one named capture")
    };
    assert_eq!(capture.group.as_ref(), "name");
    assert_eq!(capture.output.as_ref(), "matched");
    for point in [
        "fixture.take_capture_texts",
        "fixture.take_step",
        "ryo_plan::expansion::concepts::arguments::service::deduplicate_args",
        "ryo_plan::expansion::concepts::operators::service::build_operator_call",
        "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call",
    ] {
        assert_eq!(count_enters(&log.events(), point), 1, "{point}");
        assert_eq!(count_leaves(&log.events(), point), 1, "{point}");
    }
}

#[test]
fn expansion_uses_selected_readers_and_row_parser_on_success_and_refusal() {
    let log = TestEventLog::default();
    let arguments = ryo_plan::arguments::factory::new(log.clone());
    let reader = Observed {
        inner: arguments.clone(),
        log: log.clone(),
    };
    let parsers = ryo_plan::parsers::factory::new(reader.clone(), log.clone());
    let text = ryo_plan::text_ops::factory::new(reader.clone(), parsers.clone(), log.clone());
    let structured = Observed {
        inner: parsers,
        log: log.clone(),
    };
    let builders = ryo_plan::operators::factory::new(reader, structured, text, log.clone());
    let catalog = setup::operators(log.clone());
    let service = setup::expand(
        setup::relations(Off),
        catalog,
        arguments,
        builders,
        log.clone(),
    );
    let pack = PackPrograms {
        rules: vec![
            lower_fixture::pack_rule(
                0,
                "valid",
                r#"let r = rows(from=[["west","east"]], columns=["a","b"]); emit r subject "a" key("b");"#,
            ),
            lower_fixture::pack_rule(
                1,
                "invalid",
                r#"let r = rows(from=[["short"]], columns=["a","b"]); emit r subject "a" key("b");"#,
            ),
        ],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let expanded = service.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let [OperatorCall::Rows(rows)] = &expanded.steps[..] else {
        panic!("expected one admitted rows call")
    };
    let result = rows.as_ref();
    assert_eq!(
        result
            .columns
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>(),
        ["a", "b"]
    );
    assert_eq!(
        result.rows[0]
            .cells
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>(),
        ["west", "east"]
    );
    let [refusal] = expanded.unplanned.as_slice() else {
        panic!("expected a refusal for the short row")
    };
    assert!(
        matches!(&refusal.failure,ExpandedFailure::Lowering(PlanLoweringError::OperatorArgument{operator,argument}) if operator.as_ref()=="rows" && argument.as_ref()=="from")
    );
    for point in [
        "fixture.take_columns",
        "fixture.take_constant_rows",
        "fixture.take_constant",
        "ryo_plan::expansion::concepts::parsers::service::take_constant_rows",
    ] {
        assert_eq!(count_enters(&log.events(), point), 2, "{point}");
        assert_eq!(count_leaves(&log.events(), point), 2, "{point}");
    }
}

#[test]
fn expansion_separates_planned_rules_from_refused_ones() {
    let arguments = ryo_plan::arguments::factory::new(Off);
    let calls = setup::operator_calls(arguments.clone(), Off);
    let operators = setup::operators(Off);
    let conditions = select_conditions::factory::new(Off);
    let scopes = state::factory::new(Off);
    let fragments = fragment_statements::factory::new(Off, conditions.clone(), scopes.clone());
    let parts = ExpansionParts {
        relations: relations::factory::new(setup::relations(Off), Off),
        pack: pack::factory::new(Off, scopes.clone()),
        fragments: fragments.clone(),
        joins: join::factory::new(Off, conditions.clone(), fragments),
        conditions,
        scopes,
    };
    check(&super::factory::new(
        parts, operators, arguments, calls, Off,
    ));
}
fn check(service: &impl ExpansionServicePort) {
    let pack = lower_fixture::single_pack("admitted", ALPHA_ROOT_QUERY);
    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    assert_eq!(service.expand(request).rules.len(), 1);
    let declared = lower_fixture::single_pack(
        "declared",
        r#"let n = select id from "known-source"; emit n subject id key(id);"#,
    );
    let source = DeclaredShape {
        name: RelationName::from(String::from("known-source")),
        shape: Shape::from(vec![ShapeColumn {
            name: ColumnName::from(String::from("id")),
            kind: CellKind::Node,
        }]),
    };
    let expected = vec![PlanRelation {
        name: RelationName::from(String::from("known-source")),
        source: RelationSource::Declared,
        shape: Shape::from(vec![ShapeColumn {
            name: ColumnName::from(String::from("id")),
            kind: CellKind::Node,
        }]),
    }];
    let accepted = ExpandRequest {
        pack: &declared,
        hosted: &[],
        declared: &[source],
        bound_observations: &[],
    };
    assert_eq!(service.expand(accepted).relations, expected);
    let invalid = lower_fixture::single_pack(
        "refused",
        r#"let n = select id from "unknown-source"; emit n subject id key(id);"#,
    );
    let rejected = ExpandRequest {
        pack: &invalid,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    assert_eq!(service.expand(rejected).unplanned.len(), 1);
}
