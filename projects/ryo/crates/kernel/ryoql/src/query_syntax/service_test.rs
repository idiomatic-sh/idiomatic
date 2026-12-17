//! Real written expressions, operator arguments, precedence and column projections.
use super::interface::QuerySyntaxServicePort;
use crate::cases_test as cases;
use crate::query_syntax::types::ArgumentValue as Argument;
use crate::query_syntax::types::Columns;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Filter;
use crate::query_syntax::types::Joining;
use crate::query_syntax::types::Renaming;
use crate::query_syntax::types::Select;
use crate::query_syntax::types::SelectedValue;
use crate::query_syntax::types::SourceReference;
use crate::query_syntax::types::WrittenFunction;
use crate::query_syntax::types::WrittenOperand;
use crate::query_syntax::types::WrittenTest;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenParameter;
use crate::query_tokens::types::WrittenRelation;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::ColumnName;
use winnow::error::ContextError;
use winnow::error::ErrMode;
use winnow::stream::LocatingSlice;

/// The test at `place` of a select's `where`, which the row writes with no `or`.
fn test_at(select: &Select, place: usize) -> &Filter {
    let Condition::Test(filter) = &select.filters[place] else {
        panic!("the condition is a test");
    };
    filter
}

/// How many tests each alternative of an `or` holds, the alternatives in order.
fn alternatives(condition: &Condition) -> Vec<usize> {
    let Condition::Any(alternatives) = condition else {
        panic!("the condition is an or");
    };
    alternatives.iter().map(Vec::len).collect()
}

#[test]
fn a_parameter_and_a_where_filter_are_read() {
    let program = cases::parser().read("param max-lines: integer;\nlet long = select * from \"filesystem.line-count\" where lines > $max-lines;\nemit long subject path key(path);".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    assert_eq!(program.parameters[0].parameter.as_ref(), "max-lines");
    assert_eq!(program.parameters[0].kind.as_ref(), "integer");
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    assert_eq!(
        select.from.reference,
        SourceReference::Relation(WrittenRelation("filesystem.line-count".into()))
    );
    assert_eq!(test_at(select, 0).test, WrittenTest::GreaterThan);
    assert_eq!(
        test_at(select, 0).right,
        WrittenOperand::Parameter(WrittenParameter("max-lines".into()))
    );
    assert_eq!(program.emit.key, vec![ColumnName::from("path".to_owned())]);
}

#[test]
fn a_float_text_filter_is_read() {
    let program = cases::parser().read("let floats = select * from \"syntax-tree\" where float_text_gte(text, $limit);\nemit floats subject \"file\" key(\"span\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    assert_eq!(
        test_at(select, 0).test,
        WrittenTest::FloatTextGreaterThanOrEqual
    );
    assert_eq!(
        test_at(select, 0).right,
        WrittenOperand::Parameter(WrittenParameter("limit".into()))
    );
}

#[test]
fn affix_filters_and_nested_functions_are_read() {
    let program = cases::parser().read("let named = select * from \"defines\" where starts_with(name, \"Todo\") and name = concat(pascal(pkg), \"Service\") and ends_with(snake(name), kebab( camel(lower(pkg)) )) and matches(name, \"(?i)^todo\");\nemit named subject \"file\" key(\"span\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    assert_eq!(test_at(select, 0).test, WrittenTest::StartsWith);
    assert_eq!(test_at(select, 1).test, WrittenTest::Equal);
    assert_eq!(test_at(select, 2).test, WrittenTest::EndsWith);
    assert_eq!(test_at(select, 3).test, WrittenTest::Matches);
    let WrittenOperand::Function(concat) = &test_at(select, 1).right else {
        panic!("the right side is a function");
    };
    assert_eq!(concat.function, WrittenFunction::Concat);
    assert_eq!(concat.arguments.len(), 2);
    assert!(
        matches!(&concat.arguments[0], WrittenOperand::Function(inner) if inner.function == WrittenFunction::Pascal)
    );
    assert_eq!(
        concat.arguments[1],
        WrittenOperand::Text(WrittenLiteral("Service".into()))
    );
    let WrittenOperand::Function(kebab) = &test_at(select, 2).right else {
        panic!("the right side is a function");
    };
    assert_eq!(kebab.function, WrittenFunction::Kebab);
    assert!(
        matches!(&kebab.arguments[0], WrittenOperand::Function(inner) if inner.function == WrittenFunction::Camel)
    );
    let WrittenOperand::Function(camel) = &kebab.arguments[0] else {
        panic!("the kebab argument is a function");
    };
    assert!(
        matches!(&camel.arguments[0], WrittenOperand::Function(inner) if inner.function == WrittenFunction::Lower)
    );
}

#[test]
fn a_call_and_a_join_are_read() {
    let program = cases::parser().read("let functions = select * from \"syntax-tree\" where kind = \"fn\";\nlet descendants = axis(from=functions, relation=\"syntax-child\", direction=descendant, domain=\"syntax-tree\");\nlet nodes = select r.\"id\" as \"function\", l.\"id\" as \"id\" from \"syntax-tree\" as l join descendants as r on l.\"id\" = r.\"related\";\nemit nodes subject \"file\" key(\"span\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 3);
    let Expression::Call(call) = &program.steps[1].expression else {
        panic!("the step is a call");
    };
    assert_eq!(call.name.as_ref(), "axis");
    assert_eq!(
        call.arguments[2].value,
        Argument::Word(crate::query_tokens::types::WordText("descendant".into()))
    );
    let Expression::Select(select) = &program.steps[2].expression else {
        panic!("the step is a select");
    };
    assert!(matches!(&select.columns, Columns::Listed(columns) if columns.len() == 2));
    assert!(matches!(select.join, Joining::Joined(_)));
}

#[test]
fn lists_of_strings_are_read() {
    let program = cases::parser().read("let trait-files = project(from=traits, columns=[\"path\"]);\nlet free = antijoin(left=functions, right=trait-files, left-on=[\"path\"], right-on=[\"path\"]);\nemit free subject \"path\" key(\"span\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 2);
    let Expression::Call(call) = &program.steps[0].expression else {
        panic!("the step is a call");
    };
    assert_eq!(
        call.arguments[1].value,
        Argument::List(vec![Argument::Text(WrittenLiteral("path".into()))])
    );
}

#[test]
fn and_binds_tighter_than_or() {
    let program = cases::parser().read("let a = select * from \"syntax-tree\" where kind = \"a\" or kind = \"b\" and line > 1;\nemit a subject \"file\" key(\"span\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    assert_eq!(select.filters.len(), 1);
    assert_eq!(alternatives(&select.filters[0]), vec![1, 2]);
}

#[test]
fn parentheses_group_conditions() {
    let program = cases::parser().read("let a = select * from \"syntax-tree\" where (kind = \"a\" or kind = \"b\") and line > 1 and (line < 9 and line != 4);\nemit a subject \"file\" key(\"span\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    assert_eq!(select.filters.len(), 4);
    assert_eq!(alternatives(&select.filters[0]), vec![1, 1]);
    assert_eq!(test_at(select, 1).test, WrittenTest::GreaterThan);
    assert_eq!(test_at(select, 2).test, WrittenTest::LessThan);
    assert_eq!(test_at(select, 3).test, WrittenTest::NotEqual);
}

#[test]
fn a_list_after_in_is_an_alternative_for_each_value_written() {
    let program = cases::parser().read("let found = select * from \"function\" where name in [\"a\", \"b\"] and name not in [\"c\", \"d\"]; emit found subject \"file\" key(\"span\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    assert_eq!(select.filters.len(), 3);
    assert_eq!(alternatives(&select.filters[0]), vec![1, 1]);
    let tests: Vec<_> = [1, 2].map(|place| test_at(select, place).test).into();
    assert_eq!(tests, [WrittenTest::NotEqual; 2]);
}

#[test]
fn a_select_keeps_a_column_computed_by_a_function_under_its_name() {
    let program = cases::parser().read("let paths = select check, concat(l.path, \".\", name) as path, file from \"attribute\" as l; emit paths subject \"file\" key(\"path\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    let Columns::Listed(columns) = &select.columns else {
        panic!("the select lists its columns");
    };
    assert_eq!(columns.len(), 3);
    let SelectedValue::Applied(applied) = &columns[1].column else {
        panic!("the second column is computed");
    };
    assert_eq!(applied.function, WrittenFunction::Concat);
    assert_eq!(applied.arguments.len(), 3);
    assert_eq!(
        columns[1].rename,
        Renaming::Renamed(ColumnName::from("path".to_owned()))
    );
    assert!(matches!(columns[0].column, SelectedValue::Column(_)));
}

#[test]
fn a_select_keeps_a_number_column_under_its_name() {
    let program = cases::parser().read("let ranks = select alias, 0 as priority, file from \"import\"; emit ranks subject \"file\" key(\"alias\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    let Columns::Listed(columns) = &select.columns else {
        panic!("the select lists its columns");
    };
    assert_eq!(columns.len(), 3);
    let SelectedValue::Constant(WrittenOperand::Number(number)) = &columns[1].column else {
        panic!("the second column is a number, got {:?}", columns[1].column);
    };
    assert_eq!(i64::from(*number), 0);
    assert_eq!(
        columns[1].rename,
        Renaming::Renamed(ColumnName::from("priority".to_owned()))
    );
}

#[test]
fn a_where_negates_one_test_with_not() {
    let program = cases::parser().read("let caps = select * from \"name\" where form = \"a\" and not matches(name, \"^x\"); emit caps subject \"file\" key(\"id\");".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("the step is a select");
    };
    assert_eq!(select.filters.len(), 2);
    let Condition::Not(negated) = &select.filters[1] else {
        panic!(
            "the second condition is negated, got {:?}",
            select.filters[1]
        );
    };
    let [Condition::Test(test)] = negated.as_slice() else {
        panic!("one test is negated, got {negated:?}");
    };
    assert_eq!(test.test, WrittenTest::Matches);
}

#[test]
fn numeric_gte_reads_literal_and_parameter_operands_in_both_positions() {
    let query = "param limit: integer; let n = select * from \"numeric-literal\" where numeric_gte(value, $limit) and numeric_gte(86400, value); emit n subject file key(span);";
    let program = cases::parser()
        .read(QueryView::from(query))
        .expect("numeric filter parses");
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("select")
    };
    assert_eq!(
        test_at(select, 0).test,
        WrittenTest::NumericGreaterThanOrEqual
    );
    assert_eq!(
        test_at(select, 1).test,
        WrittenTest::NumericGreaterThanOrEqual
    );
    assert_eq!(
        test_at(select, 0).right,
        WrittenOperand::Parameter(WrittenParameter("limit".into()))
    );
    assert!(matches!(test_at(select, 1).left, WrittenOperand::Number(_)));
}

#[test]
fn integer_successor_reads_ordered_text_and_integer_operands() {
    let program = cases::parser().read(QueryView::from("let a = select * from \"numeric-literal\" where integer_successor(value, 43); emit a subject file key(id);"))
        .expect("successor predicate parses");
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("select")
    };
    assert_eq!(test_at(select, 0).test, WrittenTest::IntegerSuccessor);
    assert!(matches!(
        test_at(select, 0).right,
        WrittenOperand::Number(_)
    ));
}

#[test]
fn natural_lt_reads_text_and_parameter_operands() {
    let program = cases::parser().read(QueryView::from("param limit: string; let a = select * from \"function\" where natural_lt(name, $limit) and natural_lt(\"item2\", name); emit a subject file key(span);"))
        .expect("natural text predicate parses");
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("select")
    };
    assert_eq!(test_at(select, 0).test, WrittenTest::NaturalLessThan);
    assert_eq!(test_at(select, 1).test, WrittenTest::NaturalLessThan);
    assert_eq!(
        test_at(select, 0).right,
        WrittenOperand::Parameter(WrittenParameter("limit".into()))
    );
}

#[test]
fn where_is_optional_but_a_written_where_requires_a_condition() {
    let program = cases::parser()
        .read(cases::ROOT.into())
        .expect("plain select");
    let Expression::Select(select) = &program.steps[0].expression else {
        panic!("expected select")
    };
    assert_eq!(select.filters, Vec::<Condition>::new());
    for suffix in [" where", " where ", " where kind ="] {
        let expression = format!("select * from \"function\"{suffix};");
        let mut input = LocatingSlice::new(expression.as_str());
        assert!(
            matches!(
                crate::query_syntax::factory::new(crate::query_tokens::factory::new(Off), Off)
                    .expression(&mut input),
                Err(ErrMode::Cut(_))
            ),
            "a written where cannot backtrack into a call for {suffix:?}"
        );
        let query = format!(
            "let hits = select * from \"function\"{suffix}; emit hits subject file key(file);"
        );
        assert!(
            matches!(
                cases::parser().read(query.as_str().into()),
                Err(crate::ryo_ql_syntax::errors::SyntaxError::Unreadable { .. })
            ),
            "{suffix}"
        );
    }
}

#[test]
fn expression_balances_both_alternatives_and_a_refusal() {
    let kit = Recorder::default();
    let reader = crate::query_syntax::factory::new(
        crate::query_tokens::factory::new(kit.clone()),
        kit.clone(),
    );
    assert!(matches!(
        reader.expression(&mut LocatingSlice::new("select * from rows")),
        Ok(Expression::Select(_))
    ));
    assert!(matches!(
        reader.expression(&mut LocatingSlice::new("keep()")),
        Ok(Expression::Call(_))
    ));
    assert!(matches!(
        reader.expression(&mut LocatingSlice::new("keep(")),
        Err(ErrMode::Backtrack(_))
    ));
    let snapshot = kit.snapshot().expect("balanced expressions");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_ryoql::query_syntax::service::expression"].calls,
        3
    );
}

fn check(
    service: &impl for<'i> QuerySyntaxServicePort<LocatingSlice<&'i str>, ErrMode<ContextError>>,
) {
    let mut source = LocatingSlice::new("rows() tail");
    let _parsed = service.expression(&mut source).expect("accepted");
    assert_eq!(*source, " tail");
    assert!(matches!(
        service.expression(&mut LocatingSlice::new("!")),
        Err(ErrMode::Backtrack(_))
    ));
}
#[test]
fn selected_service_contract() {
    check(&super::factory::new(
        crate::query_tokens::factory::new(Off),
        Off,
    ));
}
