//! Contract and unit tests for `CompareLowererServicePort`.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareEmitWitness, CompareExpr, ComparePredicate, ScalarEquiDir,
};
use super::factory;
use super::interface::CompareLowererServicePort;
use super::types::PatternValidationCache;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchProperty, MatchValue, StructuralMatch, StructuralTest,
};
use instrumentation::Off;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindBits,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxProperty, SyntaxPropertyMask, WordText,
};
use ryo_relations::table::types::Count;

fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

fn make_lowerer() -> impl CompareLowererServicePort {
    factory::new(Off)
}

fn check(lowerer: &impl CompareLowererServicePort) {
    let caps = test_caps();
    let match_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: vec![StructuralTest::Source(WordText::from("abc"))],
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    lowerer
        .admit_match_clause(&match_clause, caps)
        .expect("contract admit_match_clause");
    let mut cache = PatternValidationCache::empty();
    lowerer
        .admit_match_clause_cached(&match_clause, caps, &mut cache)
        .expect("contract admit_match_clause_cached");

    let file_col = CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::File,
    };
    let compare_clause = CompareClause {
        bindings: vec![CompareBindingPlan {
            alias: WordText::from("a"),
            relation: WordText::from("files"),
        }],
        predicate: ComparePredicate::True,
        anchor: CompareEmitAnchor::FileColumn(file_col),
        witness: CompareEmitWitness::Absent,
        fields: Vec::new(),
    };
    lowerer
        .admit_compare_clause(&compare_clause)
        .expect("contract admit_compare_clause");
    lowerer
        .admit_compare_clause_cached(&compare_clause, &mut cache)
        .expect("contract admit_compare_clause_cached");

    let left_col = CompareExpr::Column(CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::Text,
    });
    let right_col = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count::ZERO,
        cell_type: CompareCellType::Text,
    });
    assert_eq!(
        lowerer.classify_scalar_equi_pair(&left_col, &right_col, &[Count::ZERO], Count(1_usize)),
        ScalarEquiDir::LeftProbeRightBuild
    );
    assert_eq!(
        lowerer.classify_scalar_equi_pair(&right_col, &left_col, &[Count::ZERO], Count(1_usize)),
        ScalarEquiDir::RightProbeLeftBuild
    );

    let regex = lowerer.glob_to_regex_source(&WordText::from("src/**/*.{txt,cfg}"));
    assert_eq!(regex.as_ref(), "^src/(?:.*/)?[^/]*\\.(?:txt|cfg)$");
}

#[test]
fn compare_lowerer_contract() {
    let lowerer = make_lowerer();
    check(&lowerer);
}

#[test]
fn cancels_algebraic_and_constant_capture_equi_keys() {
    let lowerer = make_lowerer();
    let col_a = CompareExpr::Column(CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::Number,
    });
    let col_b = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count::ZERO,
        cell_type: CompareCellType::Number,
    });
    let cancelled_a = CompareExpr::Subtract(Box::new(col_a.clone()), Box::new(col_a.clone()));
    let cancelled_b = CompareExpr::Subtract(Box::new(col_b.clone()), Box::new(col_b.clone()));
    assert_eq!(
        lowerer.classify_scalar_equi_pair(
            &cancelled_a,
            &cancelled_b,
            &[Count::ZERO],
            Count(1_usize)
        ),
        ScalarEquiDir::None
    );

    let const_cap_a = CompareExpr::Capture(Box::new(col_a), WordText::from("^(const)"));
    let const_cap_b = CompareExpr::Capture(Box::new(col_b), WordText::from("^(const)"));
    assert_eq!(
        lowerer.classify_scalar_equi_pair(
            &const_cap_a,
            &const_cap_b,
            &[Count::ZERO],
            Count(1_usize)
        ),
        ScalarEquiDir::None
    );
}

#[test]
fn rejects_unsupported_properties_unindexable_clauses_and_unbounded_subqueries() {
    let lowerer = make_lowerer();
    let restricted = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL - SyntaxProperty::RangeStart,
        ..test_caps()
    };
    let prop_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(3_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: vec![MatchCondition {
            left: MatchValue::Read(Count::ZERO, MatchProperty::Fact(SyntaxProperty::RangeStart)),
            comparison: Comparison::AtLeast,
            right: MatchValue::Number(Integer::from(0_i64)),
        }],
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    assert_eq!(
        lowerer.admit_match_clause(&prop_clause, restricted),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::RangeStart
        ))
    );

    let line_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Line,
            kinds: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    assert_eq!(
        lowerer.admit_match_clause(&line_clause, test_caps()),
        Err(ComparePlanError::UnindexableClause)
    );

    let outer_file = CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::File,
    };
    let outer_val = CompareColumnRef {
        binding: Count::ZERO,
        column: Count(1_usize),
        cell_type: CompareCellType::Number,
    };
    let inner_val = CompareColumnRef {
        binding: Count(1_usize),
        column: Count(1_usize),
        cell_type: CompareCellType::Number,
    };
    let unbounded_subquery = CompareClause {
        bindings: vec![CompareBindingPlan {
            alias: WordText::from("a"),
            relation: WordText::from("rows"),
        }],
        predicate: ComparePredicate::Exists {
            relation: WordText::from("other"),
            predicate: Box::new(ComparePredicate::Compare(CompareComparison {
                left_expr: CompareExpr::Column(outer_val),
                operator: Comparison::Less,
                right_expr: CompareExpr::Column(inner_val),
            })),
        },
        anchor: CompareEmitAnchor::FileColumn(outer_file),
        witness: CompareEmitWitness::Absent,
        fields: Vec::new(),
    };
    assert_eq!(
        lowerer.admit_compare_clause(&unbounded_subquery),
        Err(ComparePlanError::UnboundedJoin)
    );

    let single = lowerer.glob_to_regex_source(&WordText::from("a?.txt"));
    assert_eq!(single.as_ref(), "^a[^/]\\.txt$");

    // Verify cached admission deduplicates valid patterns and still rejects invalid ones.
    let mut cache = PatternValidationCache::empty();
    let valid_dir_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: vec![StructuralTest::Matches(WordText::from("^foo_[0-9]+$"))],
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Comments {
            rules: Box::from([WordText::from("R1")]),
            directive: WordText::from("(?P<same>noqa)"),
            entry: WordText::from("[A-Z]+[0-9]+"),
        },
    };
    lowerer
        .admit_match_clause_cached(&valid_dir_clause, test_caps(), &mut cache)
        .expect("first cached match admission succeeds");
    lowerer
        .admit_match_clause_cached(&valid_dir_clause, test_caps(), &mut cache)
        .expect("repeated cached match admission hits cache cleanly");

    let mut invalid_entry_clause = valid_dir_clause;
    invalid_entry_clause.suppression = EmissionPolicy::Comments {
        rules: Box::from([WordText::from("R2")]),
        directive: WordText::from("(?P<same>noqa)"),
        entry: WordText::from("[unclosed"),
    };
    assert_eq!(
        lowerer.admit_match_clause_cached(&invalid_entry_clause, test_caps(), &mut cache),
        Err(ComparePlanError::InvalidRegex(WordText::from("[unclosed")))
    );

    let valid_cmp = CompareClause {
        bindings: vec![CompareBindingPlan {
            alias: WordText::from("a"),
            relation: WordText::from("files"),
        }],
        predicate: ComparePredicate::Compare(CompareComparison {
            left_expr: CompareExpr::Column(outer_file),
            operator: Comparison::Matches,
            right_expr: CompareExpr::Text(WordText::from("^src/.*\\.py$")),
        }),
        anchor: CompareEmitAnchor::FileColumn(outer_file),
        witness: CompareEmitWitness::Absent,
        fields: Vec::new(),
    };
    lowerer
        .admit_compare_clause_cached(&valid_cmp, &mut cache)
        .expect("first cached compare admission succeeds");
    lowerer
        .admit_compare_clause_cached(&valid_cmp, &mut cache)
        .expect("repeated cached compare admission hits cache cleanly");

    let invalid_cmp = CompareClause {
        bindings: vec![CompareBindingPlan {
            alias: WordText::from("a"),
            relation: WordText::from("files"),
        }],
        predicate: ComparePredicate::Compare(CompareComparison {
            left_expr: CompareExpr::Column(outer_file),
            operator: Comparison::Matches,
            right_expr: CompareExpr::Text(WordText::from("(unclosed")),
        }),
        anchor: CompareEmitAnchor::FileColumn(outer_file),
        witness: CompareEmitWitness::Absent,
        fields: Vec::new(),
    };
    assert_eq!(
        lowerer.admit_compare_clause_cached(&invalid_cmp, &mut cache),
        Err(ComparePlanError::InvalidRegex(WordText::from("(unclosed")))
    );
}
