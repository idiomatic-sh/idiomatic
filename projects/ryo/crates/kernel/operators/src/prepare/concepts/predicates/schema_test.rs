//! Verify literal step predicate extraction and source column resolution.
use crate::compare::types::{
    ExpressionColumn, Function, FunctionCall, PlanConstant, PlanExpression, SourceAlias,
};
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::concepts::demands::interface::DemandsServicePort as _;
use crate::prepare::concepts::demands::service as demands;
use crate::prepare::concepts::demands::service::read_column;
use crate::prepare::service::PrepareService;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn extracts_literal_glob_and_prefix_tests_from_select() {
    let words = ryo_symbols::factory::new(Off);
    let binder = PrepareService::new(
        crate::test_worker::kernels(words.clone(), Off),
        words.clone(),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(words, Off),
        Off,
    );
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
    assert_eq!(
        read_column(&[&shape], 0.into(), &String::from("path").into()),
        Some(0.into())
    );
    let col = ExpressionColumn {
        alias: SourceAlias::Unwritten,
        column: String::from("path").into(),
    };
    let origin = demands::source(&select, &[&shape], &col).expect("column resolves");
    assert_eq!(origin.input, 0.into());
    assert_eq!(origin.column, 0.into());

    let expr = PlanExpression::Call(FunctionCall {
        function: Function::StartsWith,
        arguments: vec![
            PlanExpression::Column(col),
            PlanExpression::Literal(PlanConstant::Text(String::from("src/").into())),
        ],
    });
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut out = Vec::new();
    binder.tests(&select, &[&shape], &expr, &mut symbols, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].function, Function::StartsWith);
}
