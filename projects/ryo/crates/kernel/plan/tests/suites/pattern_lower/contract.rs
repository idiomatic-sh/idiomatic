//! Check captured top-level `PatternLowerServicePort` contract.

use instrumentation::Off;
use ryo_plan::pattern_lower::{factory as lower_factory, interface::PatternLowerServicePort as _};
use ryo_plan::pattern_plan::{
    concepts::pattern_lowerer::factory as lowerer_factory,
    types::{
        CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
        SlotNames, StructuralMatch, StructuralTest,
    },
};
use ryo_relations::description::types::{
    KindBits, KindVocabulary, KindWord, LanguageName, MultiValuedFields, WordText,
};
use ryo_relations::table::types::Count;

#[test]
fn pattern_lower_contract() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let lower = lower_factory::new(lowerer_factory::new(Off), Off);
    let clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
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
    let finalized = lower
        .finalize_clause(
            clause,
            SlotNames(vec![WordText::from("x")]),
            &vocabulary,
            Count(1),
            MultiValuedFields::EMPTY,
        )
        .expect("finalized");
    assert_eq!(finalized.root.capture, CaptureMode::Project);
    assert_eq!(
        lower.check_descendant_scans(&finalized.root, &vocabulary, MultiValuedFields::EMPTY),
        Ok(())
    );
}
