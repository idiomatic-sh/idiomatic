//! Exercise the configured literal binder and the resumable selection state.
use super::super::super::{
    schema::SelectBinder,
    schema::{BindFrame, BoundColumns, BoundSelect, SelectBindStep},
};
use crate::compare::concepts::scalar_literals::interface::ScalarLiteralsServicePort;
use crate::compare::types::{
    ExpressionColumn, Function, FunctionCall, PlanConstant, PlanExpression, Scalar, SourceAlias,
};
use crate::{
    operands::types::CountMark, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectedColumns, operator_catalog::errors::OperatorFault,
    operator_catalog::types::SelectArguments,
};
use instrumentation::Off;
use ryo_symbols::intern::{interface::InternServicePort as _, types::Dictionary};
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

#[test]
fn binding_resolves_qualified_names_and_preserves_literal_ids() {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut base = dictionaries.layer(&FrozenDictionary::default());
    let known = dictionaries.intern(&mut base, b"shared".as_slice().into());
    let mut words = dictionaries.layer(&dictionaries.freeze(base));
    let kernels = crate::test_kernels::worker(dictionaries, Off);
    let args = SelectArguments {
        sources: vec![],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    check(&kernels, &mut words, known, &args);
}

fn check(
    service: &impl ScalarLiteralsServicePort,
    words: &mut Dictionary,
    known: TextId,
    args: &SelectArguments,
) {
    let alias = |name: &str| SourceAlias::Written(name.to_owned().into());
    let aliases = [alias("left"), alias("right")];
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("key").into(),
        kind: CellKind::Symbol,
    }]);
    let shapes = [&shape, &shape];
    let mut column = ExpressionColumn {
        column: "key".to_owned().into(),
        alias: alias("right"),
    };
    let Ok(Scalar::Column(source, index, kind)) =
        service.column(&column, &shapes, aliases.iter(), words)
    else {
        panic!("the explicit alias selects the second source");
    };
    assert_eq!(
        (usize::from(source), u32::from(index), kind),
        (1, 0, CellKind::Symbol)
    );
    column.alias = alias("unknown");
    assert_eq!(
        service
            .column(&column, &shapes, aliases.iter(), words)
            .err(),
        Some(OperatorFault::MissingInput)
    );

    let expected = (CellKind::Symbol, u64::from(u32::from(known)));
    let Scalar::Value(literal_kind, literal_value) =
        service.literal(words, b"shared".as_slice().into())
    else {
        panic!("a literal binds to its symbol word");
    };
    assert_eq!((literal_kind, u64::from(literal_value)), expected);
    column.alias = SourceAlias::Unwritten;
    column.column = "shared".to_owned().into();
    let Ok(Scalar::Value(fallback_kind, fallback_value)) =
        service.column(&column, &shapes, aliases.iter(), words)
    else {
        panic!("an unqualified non-column is retained as a literal");
    };
    assert_eq!((fallback_kind, u64::from(fallback_value)), expected);

    let expr = PlanExpression::Literal(PlanConstant::Text("shared".to_owned().into()));
    let call = literal_match(&expr);
    let mut binder = SelectBinder::from(args);
    let Ok(Some(Err(SelectBindStep::NeedLiteral(function, pattern)))) =
        service.descend_call(&mut binder, &call, &[], words)
    else {
        panic!("a constant regular expression requires compilation");
    };
    assert_eq!((function, pattern.as_ref()), (Function::Matches, "^s"));
    assert!(
        matches!(binder.frames.as_slice(), [BindFrame::AwaitLiteral { target, .. }] if **target == expr)
    );
    assert_eq!(
        service
            .step_select_inner(&mut binder, Some(Err(OperatorFault::NotRun)), &[], words)
            .err(),
        Some(OperatorFault::NotRun)
    );
    let invalid = nested_globs(&expr);
    let list = PlanExpression::List(vec![]);
    let mut fresh = SelectBinder::from(args);
    assert_eq!(
        service.descend_call(&mut fresh, &invalid, &[], words).err(),
        Some(OperatorFault::WrongBinding)
    );
    assert!(fresh.frames.is_empty());
    let Ok(Some(Ok(Scalar::Value(expression_kind, expression_value)))) =
        service.descend_expression(&mut fresh, &expr, &[], words)
    else {
        panic!("the expression binds to the existing symbol");
    };
    assert_eq!((expression_kind, u64::from(expression_value)), expected);
    assert_eq!(
        service
            .descend_expression(&mut fresh, &list, &[], words)
            .err(),
        Some(OperatorFault::WrongBinding)
    );
    let Ok(SelectBindStep::Done(BoundSelect {
        condition: Scalar::Value(condition_kind, condition_value),
        columns: BoundColumns::All,
        admission: None,
    })) = service.step_select_inner(&mut fresh, None, &[], words)
    else {
        panic!("the original selection still accepts every row");
    };
    assert_eq!(
        (condition_kind, u64::from(condition_value)),
        (CellKind::Flag, 1)
    );
}

fn literal_match(expr: &PlanExpression) -> FunctionCall {
    FunctionCall {
        function: Function::Matches,
        arguments: vec![
            expr.clone(),
            PlanExpression::Literal(PlanConstant::Text("^s".to_owned().into())),
        ],
    }
}

fn nested_globs(expr: &PlanExpression) -> FunctionCall {
    FunctionCall {
        function: Function::GlobAny,
        arguments: vec![
            expr.clone(),
            PlanExpression::List(vec![PlanExpression::List(vec![])]),
        ],
    }
}
