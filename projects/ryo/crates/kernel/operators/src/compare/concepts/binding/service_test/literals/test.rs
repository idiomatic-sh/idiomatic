//! Exercise the configured literal binder and the resumable selection state.
use super::super::super::{
    interface::BindingServicePort,
    schema::SelectBinder,
    schema::{BindFrame, BoundColumns, BoundSelect, SelectBindStep},
};
use super::super::PureBinder;
use super::fixtures::{CompilerRequest, Resolved};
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
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut base = dictionaries.layer(&FrozenDictionary::default());
    let known = dictionaries.intern(&mut base, b"shared".as_slice().into());
    let frozen = dictionaries.freeze(base);
    let mut reference = dictionaries.layer(&frozen);
    let local = dictionaries.intern(&mut reference, b"local".as_slice().into());
    assert_ne!(known, local);
    let mut words = dictionaries.layer(&frozen);
    let mut second = dictionaries.layer(&frozen);
    let binder = PureBinder::new(dictionaries.clone(), Off);
    let args = SelectArguments {
        sources: vec![],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    check(&binder, &mut words, known, local);
    let resolver = super::super::super::factory::new(Off, dictionaries);
    check(&resolver, &mut second, known, local);
    check_traversal(&resolver, &mut second, known, &args);
}

fn check(
    service: &impl ScalarLiteralsServicePort,
    words: &mut Dictionary,
    known: TextId,
    local: TextId,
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
    let resolved = Resolved::Column(1, 0, CellKind::Symbol);
    assert_eq!(
        service
            .column(&column, &shapes, aliases.iter(), words)
            .map(|value| Resolved::from(&value)),
        Ok(resolved)
    );
    column.alias = alias("unknown");
    assert_eq!(
        service
            .column(&column, &shapes, aliases.iter(), words)
            .map(|value| Resolved::from(&value)),
        Err(OperatorFault::MissingInput)
    );
    column.alias = alias("left");
    assert_eq!(
        service
            .column(&column, &shapes, aliases.iter(), words)
            .map(|value| Resolved::from(&value)),
        Ok(Resolved::Column(0, 0, CellKind::Symbol))
    );
    let expected = Resolved::Value(CellKind::Symbol, u64::from(u32::from(known)));
    assert_eq!(
        service.literal(words, b"shared".as_slice().into()),
        expected
    );
    assert_eq!(
        service.literal(words, b"local".as_slice().into()),
        Resolved::Value(CellKind::Symbol, u64::from(u32::from(local)))
    );
    assert_eq!(
        service.literal(words, b"shared".as_slice().into()),
        expected
    );
    column.alias = SourceAlias::Unwritten;
    column.column = "shared".to_owned().into();
    assert_eq!(
        service
            .column(&column, &shapes, aliases.iter(), words)
            .map(|value| Resolved::from(&value)),
        Ok(expected)
    );
}

fn check_traversal(
    service: &impl BindingServicePort,
    words: &mut Dictionary,
    known: TextId,
    args: &SelectArguments,
) {
    let expected = (CellKind::Symbol, u64::from(u32::from(known)));
    let tested = |expr: PlanExpression| SelectArguments {
        condition: RowCondition::Tested(expr.into()),
        ..args.clone()
    };
    let expr = PlanExpression::Literal(PlanConstant::Text("shared".to_owned().into()));
    let call = literal_match(&expr);
    let request = tested(PlanExpression::Call(call));
    let mut binder = SelectBinder::from(&request);
    assert_eq!(
        service
            .bind_select_step(&mut binder, None.into(), &[], words)
            .map(|step| CompilerRequest::from(&step)),
        Ok(CompilerRequest::Literal(
            Function::Matches,
            "^s".to_owned().into()
        ))
    );
    assert!(
        matches!(binder.frames.as_slice(), [BindFrame::AwaitLiteral { target, .. }] if **target == expr)
    );
    assert_eq!(
        service
            .bind_select_step(
                &mut binder,
                Some(Err(OperatorFault::NotRun)).into(),
                &[],
                words
            )
            .err(),
        Some(OperatorFault::NotRun)
    );
    for wrong in [
        PlanExpression::Call(nested_globs(&expr)),
        PlanExpression::List(vec![]),
    ] {
        let invalid_request = tested(wrong);
        let mut fresh = SelectBinder::from(&invalid_request);
        assert_eq!(
            service
                .bind_select_step(&mut fresh, None.into(), &[], words)
                .err(),
            Some(OperatorFault::WrongBinding)
        );
        assert!(fresh.frames.is_empty());
    }
    let literal_request = tested(expr);
    let mut literal = SelectBinder::from(&literal_request);
    let Ok(SelectBindStep::Done(BoundSelect {
        condition: Scalar::Value(expression_kind, expression_value),
        columns: BoundColumns::All,
        admission: None,
    })) = service.bind_select_step(&mut literal, None.into(), &[], words)
    else {
        panic!("the expression binds to the existing symbol");
    };
    assert_eq!((expression_kind, u64::from(expression_value)), expected);
    let mut fresh = SelectBinder::from(args);
    let Ok(SelectBindStep::Done(BoundSelect {
        condition: Scalar::Value(condition_kind, condition_value),
        columns: BoundColumns::All,
        admission: None,
    })) = service.bind_select_step(&mut fresh, None.into(), &[], words)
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
