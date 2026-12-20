//! Verify literal step predicate extraction and source column resolution.
use crate::compare::types::{
    ExpressionColumn, Function, FunctionCall, PlanConstant, PlanExpression, SourceAlias,
};
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::concepts::demands::interface::DemandsServicePort as _;
use crate::prepare::types::StepTests;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn extracts_literal_glob_and_prefix_tests_from_select() {
    let words = crate::kernel_fixture::symbols(Off);
    let binder = crate::prepare::concepts::demands::factory::new(words, Off);
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("path").into(),
        kind: CellKind::Symbol,
    }]);
    let select = SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        condition: RowCondition::Every,
        columns: SelectedColumns::All,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let col = ExpressionColumn {
        alias: SourceAlias::Unwritten,
        column: String::from("path").into(),
    };
    let expr = PlanExpression::Call(FunctionCall {
        function: Function::StartsWith,
        arguments: vec![
            PlanExpression::Column(col),
            PlanExpression::Literal(PlanConstant::Text(String::from("src/").into())),
        ],
    });
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let mut out = StepTests::default();
    binder.tests(&select, &[&shape], &expr, &mut symbols, &mut out);
    assert_eq!(out.0.len(), 1);
    assert_eq!(out.0[0].input, 0.into());
    assert_eq!(out.0[0].column, 0.into());
    assert_eq!(out.0[0].function, Function::StartsWith);
}
