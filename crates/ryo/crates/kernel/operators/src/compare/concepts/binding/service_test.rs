//! Verify scalar expression binding resolves columns, literals, and patterns.
use super::service::bind_pure;
use crate::compare::types::{
    ExpressionColumn, Function, FunctionCall, PlanConstant, PlanExpression, Scalar, SourceAlias,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::{FrozenDictionary, intern::service::layer};
use ryo_table::{CellKind, Shape, ShapeColumn};

#[test]
fn binds_columns_literals_and_patterns() {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("name").into(),
        kind: CellKind::Symbol,
    }]);
    let shapes = [&shape];
    let aliases = [SourceAlias::Unwritten];
    let mut symbols = layer(&FrozenDictionary::default());
    let mut admission = None;
    let expr = PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                alias: SourceAlias::Unwritten,
                column: String::from("name").into(),
            }),
            PlanExpression::Literal(PlanConstant::Text(String::from("^a+$").into())),
        ],
    });
    let bound = bind_pure(&expr, &shapes, aliases.iter(), &mut symbols, &mut admission)
        .expect("valid pattern binds");
    assert!(matches!(bound, Scalar::Test(..)));
    assert!(admission.is_none());

    let bad = PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                alias: SourceAlias::Unwritten,
                column: String::from("name").into(),
            }),
            PlanExpression::Literal(PlanConstant::Text(String::from("[unclosed").into())),
        ],
    });
    let deferred = bind_pure(&bad, &shapes, aliases.iter(), &mut symbols, &mut admission)
        .expect("invalid regex is deferred to reached rows");
    assert!(matches!(deferred, Scalar::RejectedPattern(..)));
    assert!(matches!(
        admission.as_deref(),
        Some(OperatorFault::InvalidPattern { .. })
    ));
}
