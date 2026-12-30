//! External contract tests for Stage-2 `compare` compilation and execution.

use crate::composition::FixtureProvider;
use instrumentation::Off;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_operators::compare::concepts::{compare_compiler, compare_executor};
use ryo_operators::compare::factory as compare_factory;
use ryo_operators::compare::interface::CompareServicePort as _;
use ryo_operators::compare::schema::{CompareCell, CompareRow, ExtractedRow, RelationSet};
use ryo_operators::direct_match::concepts::compiler;
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareEmitAnchor,
    ComparePlan, ComparePredicate, ExtractPlan,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

#[test]
fn compare_compiles_and_executes_single_relation_clause() {
    let file_name = include_str!("../../fixtures/compare/join/input.txt").trim();
    let expected: usize = include_str!("../../fixtures/compare/join/expected.txt")
        .trim()
        .parse()
        .expect("numeric hit count");
    let svc = compare_factory::new(
        compiler::factory::new(Off),
        compare_compiler::factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                ryo_plan::pattern_lower::factory::new(
                    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                    Off,
                ),
                Off,
            ),
            Off,
        ),
        compare_executor::factory::new(Off),
        Off,
    );
    let plan = ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![CompareBindingPlan {
                alias: WordText::from("r0"),
                relation: WordText::from("items"),
            }],
            predicate: ComparePredicate::True,
            anchor: CompareEmitAnchor::FileColumn(CompareColumnRef {
                binding: Count(0),
                column: Count(0),
                cell_type: CompareCellType::File,
            }),
            fields: Vec::new(),
        }],
    };
    let program = svc.compile(&[plan]).expect("compare plan compiles");
    assert_eq!(svc.clause_count(&program), Count(1));
    let relation = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("file")]),
        rows: vec![CompareRow {
            cells: Box::new([CompareCell::File(Box::from(file_name))]),
        }],
    };
    let hits = svc
        .execute(&program, &[relation])
        .expect("compare executes");
    assert_eq!(hits.len(), expected);

    let empty_extract = svc
        .compile_extract_with_capabilities(
            &[],
            FixtureProvider::for_source(b"").capabilities(),
            &ExtractPlan {
                schemas: Vec::new(),
                clauses: Vec::new(),
            },
        )
        .expect("empty extract compiles");
    assert_eq!(svc.extract_is_empty(&empty_extract), Flag::Raised);
    assert!(svc.extract_relations(&empty_extract).is_empty());
    let empty_rows: &[ExtractedRow] = &[];
    let built: Vec<RelationSet> = svc
        .build_relation_sets(&empty_extract, empty_rows)
        .expect("empty extract builds");
    assert!(built.is_empty());
}
