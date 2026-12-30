//! Unit tests proving every `CompareCompileError` and `CompareExecError` variant is reachable and matched.

use super::concepts::compare_compiler::factory as compare_compiler_factory;
use super::concepts::compare_executor::factory as compare_executor_factory;
use super::concepts::ir::schema::{
    CompiledCompareClause, CompiledCompareExpr, CompiledEmitField, CycleId, FieldName, RelationId,
    ScalarInt,
};
use super::errors::{CompareCompileError, CompareExecError};
use super::factory as compare_factory;
use super::interface::CompareServicePort;
use super::schema::{
    CompareCell, CompareProgram, CompareRow, ExtractProgram, ExtractRelationHeader, ExtractedRow,
    RelationSet,
};
use crate::direct_match::concepts::compiler::factory as direct_compiler_factory;
use crate::direct_match::errors::DirectCompileError;
use instrumentation::Off;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};
use ryo_language::{KindBits, SyntaxProperty};
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareEmitField, CompareExpr, ComparePlan, ComparePredicate, ExtractClause,
    ExtractColumnPlan, ExtractExpr, ExtractPlan, RelationColumnSchema, RelationSchema,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchProperty, MatchValue, StructuralMatch,
};
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask};
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;

fn empty_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::EMPTY,
        token_properties: SyntaxPropertyMask::EMPTY,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

fn minimal_match_clause() -> MatchClause {
    MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits(1_u16)],
            tests: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
            capture: CaptureMode::Project,
            edges: Vec::new(),
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    }
}

fn file_anchor(binding: usize, column: usize) -> CompareEmitAnchor {
    CompareEmitAnchor::FileColumn(CompareColumnRef {
        binding: Count(binding),
        column: Count(column),
        cell_type: CompareCellType::File,
    })
}

fn one_binding_clause(predicate: ComparePredicate, fields: Vec<CompareEmitField>) -> ComparePlan {
    ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![CompareBindingPlan {
                alias: WordText::from("r0"),
                relation: WordText::from("items"),
            }],
            predicate,
            anchor: file_anchor(0_usize, 0_usize),
            fields,
        }],
    }
}

fn make_compare_svc() -> impl CompareServicePort {
    compare_factory::new(
        direct_compiler_factory::new(Off),
        compare_compiler_factory::new(
            ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(
                ryo_plan::pattern_lower::factory::new(
                    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                    Off,
                ),
                Off,
            ),
            Off,
        ),
        compare_executor_factory::new(Off),
        Off,
    )
}

#[test]
fn compile_error_conversion_and_every_compile_variant_is_reached() {
    let converted = CompareCompileError::from(DirectCompileError::UnsupportedProperty(
        SyntaxProperty::StaticName,
    ));
    assert!(matches!(converted, CompareCompileError::DirectCompile(_)));

    let svc = make_compare_svc();

    // EmptyBindings
    let empty_bindings = ComparePlan {
        clauses: vec![CompareClause {
            bindings: Vec::new(),
            predicate: ComparePredicate::True,
            anchor: file_anchor(0_usize, 0_usize),
            fields: Vec::new(),
        }],
    };
    assert!(matches!(
        svc.compile(&[empty_bindings]),
        Err(CompareCompileError::EmptyBindings)
    ));

    // UnboundedJoin
    let cartesian = ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![
                CompareBindingPlan {
                    alias: WordText::from("a"),
                    relation: WordText::from("a"),
                },
                CompareBindingPlan {
                    alias: WordText::from("b"),
                    relation: WordText::from("b"),
                },
            ],
            predicate: ComparePredicate::True,
            anchor: file_anchor(0_usize, 0_usize),
            fields: Vec::new(),
        }],
    };
    assert!(matches!(
        svc.compile(&[cartesian]),
        Err(CompareCompileError::UnboundedJoin)
    ));

    // InvalidRegex
    let bad_regex = one_binding_clause(
        ComparePredicate::Compare(CompareComparison {
            left_expr: CompareExpr::Column(CompareColumnRef {
                binding: Count(0_usize),
                column: Count(0_usize),
                cell_type: CompareCellType::Text,
            }),
            operator: Comparison::Matches,
            right_expr: CompareExpr::Text(WordText::from("[")),
        }),
        Vec::new(),
    );
    assert!(matches!(
        svc.compile(&[bad_regex]),
        Err(CompareCompileError::InvalidRegex)
    ));

    // UnsupportedTupleConversion
    let bad_tuple_emit = one_binding_clause(
        ComparePredicate::True,
        vec![CompareEmitField {
            name: WordText::from("pair"),
            expr: CompareExpr::Tuple(vec![CompareExpr::Text(WordText::from("x"))]),
        }],
    );
    assert!(matches!(
        svc.compile(&[bad_tuple_emit]),
        Err(CompareCompileError::UnsupportedTupleConversion)
    ));

    // ReservedRelation
    let reserved = ExtractPlan {
        schemas: vec![RelationSchema {
            name: WordText::from("files"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("f"),
                cell_type: CompareCellType::File,
            }],
        }],
        clauses: Vec::new(),
    };
    assert!(matches!(
        svc.compile_extract_with_capabilities(&[], empty_caps(), &reserved),
        Err(CompareCompileError::ReservedRelation)
    ));

    // DuplicateRelation
    let dup_schema = RelationSchema {
        name: WordText::from("items"),
        columns: vec![RelationColumnSchema {
            name: WordText::from("f"),
            cell_type: CompareCellType::File,
        }],
    };
    let duplicate = ExtractPlan {
        schemas: vec![dup_schema.clone(), dup_schema],
        clauses: Vec::new(),
    };
    assert!(matches!(
        svc.compile_extract_with_capabilities(&[], empty_caps(), &duplicate),
        Err(CompareCompileError::DuplicateRelation)
    ));

    // UnknownRelation
    let unknown = ExtractPlan {
        schemas: Vec::new(),
        clauses: vec![ExtractClause {
            relation: WordText::from("missing"),
            matcher: minimal_match_clause(),
            columns: Vec::new(),
        }],
    };
    assert!(matches!(
        svc.compile_extract_with_capabilities(&[], empty_caps(), &unknown),
        Err(CompareCompileError::UnknownRelation)
    ));

    // UnsupportedExtractExpr
    let unsupported_expr = ExtractPlan {
        schemas: vec![RelationSchema {
            name: WordText::from("items"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("t"),
                cell_type: CompareCellType::Text,
            }],
        }],
        clauses: vec![ExtractClause {
            relation: WordText::from("items"),
            matcher: minimal_match_clause(),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("t"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Tuple(Vec::new())),
            }],
        }],
    };
    assert!(matches!(
        svc.compile_extract_with_capabilities(&[], empty_caps(), &unsupported_expr),
        Err(CompareCompileError::UnsupportedExtractExpr)
    ));

    // DirectCompile via unsupported fact capability
    let unsupported_prop = ExtractPlan {
        schemas: vec![RelationSchema {
            name: WordText::from("items"),
            columns: vec![RelationColumnSchema {
                name: WordText::from("n"),
                cell_type: CompareCellType::Text,
            }],
        }],
        clauses: vec![ExtractClause {
            relation: WordText::from("items"),
            matcher: minimal_match_clause(),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("n"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Read(
                    Count(0_usize),
                    MatchProperty::Fact(SyntaxProperty::StaticName),
                )),
            }],
        }],
    };
    assert!(matches!(
        svc.compile_extract_with_capabilities(&[], empty_caps(), &unsupported_prop),
        Err(CompareCompileError::DirectCompile(_))
    ));
}

#[test]
fn every_exec_error_variant_is_reached() {
    let svc = make_compare_svc();
    let simple_prog = svc
        .compile(&[one_binding_clause(ComparePredicate::True, Vec::new())])
        .expect("simple clause compiles");

    // MissingRelation
    assert!(matches!(
        svc.execute(&simple_prog, &[]),
        Err(CompareExecError::MissingRelation)
    ));

    // DuplicateRelation
    let empty_table = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("f")]),
        rows: Vec::new(),
    };
    assert!(matches!(
        svc.execute(&simple_prog, &[empty_table.clone(), empty_table]),
        Err(CompareExecError::DuplicateRelation)
    ));

    // ColumnOutOfBounds
    let narrow_table = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("f")]),
        rows: vec![CompareRow {
            cells: Box::new([]),
        }],
    };
    assert!(matches!(
        svc.execute(&simple_prog, &[narrow_table]),
        Err(CompareExecError::ColumnOutOfBounds)
    ));

    // InvalidAnchorCell
    let numeric_anchor_table = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("f")]),
        rows: vec![CompareRow {
            cells: Box::new([CompareCell::Number(42_i64)]),
        }],
    };
    assert!(matches!(
        svc.execute(&simple_prog, &[numeric_anchor_table]),
        Err(CompareExecError::InvalidAnchorCell)
    ));

    // InvalidRelationIndex via ExtractProgram::build_tables
    let empty_compiled = svc
        .compile_extract_with_capabilities(
            &[],
            empty_caps(),
            &ExtractPlan {
                schemas: Vec::new(),
                clauses: Vec::new(),
            },
        )
        .expect("empty extract plan compiles");
    let extract = ExtractProgram {
        direct: empty_compiled.direct,
        relations: Box::new([ExtractRelationHeader {
            name: Box::from("items"),
            columns: Box::new([Box::from("f")]),
        }]),
        specs: Box::new([]),
    };
    assert!(matches!(
        svc.build_relation_sets(
            &extract,
            &[ExtractedRow {
                relation_index: 5_usize,
                row: CompareRow {
                    cells: Box::new([CompareCell::File(Box::from("item_a"))]),
                },
            }]
        ),
        Err(CompareExecError::InvalidRelationIndex)
    ));

    // MissingSccIndex via unindexed CycleId in internal CompareProgram
    let one_row_table = RelationSet {
        name: Box::from("items"),
        columns: Box::new([Box::from("f")]),
        rows: vec![CompareRow {
            cells: Box::new([CompareCell::File(Box::from("item_a"))]),
        }],
    };
    let missing_scc_prog = CompareProgram {
        relations: Box::new([Box::from("items")]),
        clauses: Box::new([CompiledCompareClause {
            rule: Count(0_usize),
            binding_count: Count(1_usize),
            seed_binding: Count(0_usize),
            seed_relation: RelationId(0_usize),
            seed_local_filters: Box::new([]),
            join_steps: Box::new([]),
            subqueries: Box::new([]),
            cycles: Box::new([]),
            top_subqueries: Box::new([]),
            top_cycles: Box::new([CycleId(0_usize)]),
            residual_predicates: Box::new([]),
            anchor: file_anchor(0_usize, 0_usize),
            fields: Box::new([]),
        }]),
    };
    assert!(matches!(
        svc.execute(&missing_scc_prog, std::slice::from_ref(&one_row_table)),
        Err(CompareExecError::MissingSccIndex)
    ));

    // UnsupportedTupleConversion at runtime via tuple emit field in internal CompareProgram
    let tuple_emit_prog = CompareProgram {
        relations: Box::new([Box::from("items")]),
        clauses: Box::new([CompiledCompareClause {
            rule: Count(0_usize),
            binding_count: Count(1_usize),
            seed_binding: Count(0_usize),
            seed_relation: RelationId(0_usize),
            seed_local_filters: Box::new([]),
            join_steps: Box::new([]),
            subqueries: Box::new([]),
            cycles: Box::new([]),
            top_subqueries: Box::new([]),
            top_cycles: Box::new([]),
            residual_predicates: Box::new([]),
            anchor: file_anchor(0_usize, 0_usize),
            fields: Box::new([CompiledEmitField {
                name: FieldName(Box::from("bad")),
                expr: CompiledCompareExpr::Tuple(vec![CompiledCompareExpr::Number(ScalarInt(
                    1_i64,
                ))]),
            }]),
        }]),
    };
    assert!(matches!(
        svc.execute(&tuple_emit_prog, &[one_row_table]),
        Err(CompareExecError::UnsupportedTupleConversion)
    ));

    // JoinExplosion via degenerate many-to-many join on identical key
    let fanout_plan = ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![
                CompareBindingPlan {
                    alias: WordText::from("l"),
                    relation: WordText::from("left"),
                },
                CompareBindingPlan {
                    alias: WordText::from("r"),
                    relation: WordText::from("right"),
                },
            ],
            predicate: ComparePredicate::Compare(CompareComparison {
                left_expr: CompareExpr::Column(CompareColumnRef {
                    binding: Count(0_usize),
                    column: Count(0_usize),
                    cell_type: CompareCellType::Text,
                }),
                operator: Comparison::Equal,
                right_expr: CompareExpr::Column(CompareColumnRef {
                    binding: Count(1_usize),
                    column: Count(0_usize),
                    cell_type: CompareCellType::Text,
                }),
            }),
            anchor: file_anchor(0_usize, 1_usize),
            fields: vec![CompareEmitField {
                name: WordText::from("rhs"),
                expr: CompareExpr::Column(CompareColumnRef {
                    binding: Count(1_usize),
                    column: Count(1_usize),
                    cell_type: CompareCellType::Text,
                }),
            }],
        }],
    };
    let fanout_prog = svc.compile(&[fanout_plan]).expect("fanout plan compiles");
    let make_rows = |count: i64| -> Vec<CompareRow> {
        (0_i64..count)
            .map(|idx| CompareRow {
                cells: Box::new([
                    CompareCell::Text(Box::from("same")),
                    CompareCell::Text(Box::from(idx.to_string())),
                ]),
            })
            .collect()
    };
    let left_table = RelationSet {
        name: Box::from("left"),
        columns: Box::new([Box::from("k"), Box::from("v")]),
        rows: make_rows(200_i64),
    };
    let right_table = RelationSet {
        name: Box::from("right"),
        columns: Box::new([Box::from("k"), Box::from("v")]),
        rows: make_rows(200_i64),
    };
    assert!(matches!(
        svc.execute(&fanout_prog, &[left_table, right_table]),
        Err(CompareExecError::JoinExplosion)
    ));
}
