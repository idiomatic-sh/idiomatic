//! Unit tests proving `ComparePlanError` variants and `From<PatternFault>` conversion.

use super::concepts::compare_lowerer;
use super::concepts::compare_lowerer::interface::CompareLowererServicePort as _;
use super::errors::ComparePlanError;
use super::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareEmitWitness, CompareExpr, ComparePredicate,
};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchProperty, MatchValue, PatternFault, StructuralMatch,
};
use instrumentation::Off;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindBits,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxProperty, SyntaxPropertyMask, WordText,
};
use ryo_relations::table::types::Count;

fn err_caps() -> ProviderCapabilities {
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

#[test]
fn reaches_pattern_capability_dispatch_regex_and_join_error_variants() {
    let lowerer = compare_lowerer::factory::new(Off);
    let caps = err_caps();

    assert_eq!(
        ComparePlanError::from(PatternFault::Kind(WordText::from("ghost"))),
        ComparePlanError::Pattern(PatternFault::Kind(WordText::from("ghost")))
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
        lowerer.admit_match_clause(&line_clause, caps),
        Err(ComparePlanError::UnindexableClause)
    );

    let restricted = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL - SyntaxProperty::RangeStart,
        ..caps
    };
    let prop_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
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

    let file_col = CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::File,
    };
    let bad_regex_compare = CompareClause {
        bindings: vec![CompareBindingPlan {
            alias: WordText::from("a"),
            relation: WordText::from("rows"),
        }],
        predicate: ComparePredicate::Compare(CompareComparison {
            left_expr: CompareExpr::Column(file_col),
            operator: Comparison::Matches,
            right_expr: CompareExpr::Text(WordText::from("[")),
        }),
        anchor: CompareEmitAnchor::FileColumn(file_col),
        witness: CompareEmitWitness::Absent,
        fields: Vec::new(),
    };
    assert!(matches!(
        lowerer.admit_compare_clause(&bad_regex_compare),
        Err(ComparePlanError::InvalidRegex(_))
    ));

    let empty_bindings_compare = CompareClause {
        bindings: Vec::new(),
        predicate: ComparePredicate::True,
        anchor: CompareEmitAnchor::FileColumn(file_col),
        witness: CompareEmitWitness::Absent,
        fields: Vec::new(),
    };
    assert_eq!(
        lowerer.admit_compare_clause(&empty_bindings_compare),
        Err(ComparePlanError::InvalidExpression)
    );
}
