//! Unit proofs exercising single-pass canonical `ExtractPlan`, `ComparePlan`, and capability conversions.

use super::types::{CapabilityAtoms, ComparePlanAtoms, ExtractPlanAtoms, GrammarAtoms};
use crate::domain::match_digest::types::{CanonicalAtom, CanonicalByte, CanonicalI64};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldCode,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxProperty, SyntaxPropertyMask,
};
use ryo_plan::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareComparison,
    CompareEmitAnchor, CompareEmitField, CompareEmitWitness, CompareExpr, ComparePlan,
    ComparePredicate, ExtractPlan,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{GrammarClosure, WordText};
use ryo_relations::table::types::Count;

#[test]
fn compare_extract_and_capability_conversions_emit_deterministic_canonical_atoms() {
    let col = CompareColumnRef {
        binding: Count(0_usize),
        column: Count(0_usize),
        cell_type: CompareCellType::Text,
    };
    let compare_plan = ComparePlan {
        clauses: vec![CompareClause {
            bindings: vec![CompareBindingPlan {
                alias: WordText::from("a"),
                relation: WordText::from("imports"),
            }],
            predicate: ComparePredicate::Compare(CompareComparison {
                left_expr: CompareExpr::CharLen(Box::new(CompareExpr::Column(col))),
                operator: Comparison::Greater,
                right_expr: CompareExpr::Number(Integer::from(3_i64)),
            }),
            anchor: CompareEmitAnchor::FileColumn(col),
            witness: CompareEmitWitness::Absent,
            fields: vec![CompareEmitField {
                name: WordText::from("target"),
                expr: CompareExpr::Lower(Box::new(CompareExpr::Column(col))),
            }],
        }],
    };
    let empty_extract = ExtractPlan::empty();
    let extract_atoms = ExtractPlanAtoms::from(&empty_extract);
    let compare_atoms = ComparePlanAtoms::from(&compare_plan);
    assert_eq!(compare_atoms, ComparePlanAtoms::from(&compare_plan));
    assert!(!extract_atoms.0.is_empty());
    assert!(
        compare_atoms
            .0
            .contains(&CanonicalAtom::I64(CanonicalI64(3_i64)))
    );
    assert_eq!(
        CanonicalByte::from(CompareCellType::Span),
        CanonicalByte(3_u8)
    );

    let mut caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::EMPTY,
        token_properties: SyntaxPropertyMask::EMPTY,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let base_caps = CapabilityAtoms::from(&caps);
    caps.supported_properties |= SyntaxProperty::StaticName;
    caps.multi_valued_fields |= FieldCode(65_u16);
    assert_ne!(base_caps, CapabilityAtoms::from(&caps));

    let grammar = GrammarClosure {
        root: 1_u16,
        children: vec![2_u16],
        descendants: vec![3_u16],
    };
    assert_eq!(GrammarAtoms::from(&grammar).0.len(), 5_usize);
}
