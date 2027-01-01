//! Contract tests for `PatternLowerServicePort`.

use super::factory;
use super::interface::PatternLowerServicePort;
use crate::pattern_plan::concepts::pattern_lowerer::factory as lowerer_factory;
use crate::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    SlotNames, StructuralMatch, StructuralTest,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    KindBits, KindVocabulary, KindWord, LanguageName, MultiValuedFields, WordText,
};
use ryo_relations::table::types::Count;

/// Shared contract checker verifying both `PatternLowerServicePort` operations.
fn check(svc: impl PatternLowerServicePort) {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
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
    let finalized = svc
        .finalize_clause(
            clause,
            SlotNames(vec![WordText::from("x")]),
            &vocabulary,
            Count(1),
            MultiValuedFields::EMPTY,
        )
        .expect("finalize_clause");
    assert_eq!(finalized.root.capture, CaptureMode::Project);
    assert_eq!(
        svc.check_descendant_scans(&finalized.root, &vocabulary, MultiValuedFields::EMPTY),
        Ok(())
    );
}

#[test]
fn delegates_all_pattern_lower_operations() {
    check(factory::new(lowerer_factory::new(Off), Off));
}
