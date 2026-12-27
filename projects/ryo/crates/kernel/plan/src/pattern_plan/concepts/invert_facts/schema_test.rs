//! Unit tests for `InvertVocabIndex` and single-pass `InvertTreeFacts`.

use super::schema::selectivity::NarrowFieldDepth;
use super::schema::{
    InvertNodeShape, InvertPresence, InvertRootStatus, InvertTreeFacts, InvertVocabIndex,
    UpwardStepKind,
};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, LineSpatialFilter, MatchCondition, MatchElement,
    MatchProperty, MatchValue, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{FieldCode, KindBits};
use ryo_relations::description::types::{
    GrammarClosure, KindVocabulary, KindWord, LanguageName, MultiValuedFields, SyntaxProperty,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

#[test]
fn summarizes_grammar_roots_acyclicity_and_upward_edge_eligibility() {
    let vocab_raw = KindVocabulary {
        grammar: vec![GrammarClosure {
            root: 1,
            children: vec![2],
            descendants: vec![2],
        }],
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "branch", "leaf"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let vocab = InvertVocabIndex::from(&vocab_raw);
    let shape = StructuralMatch {
        element: MatchElement::Node,
        kinds: vec![KindBits::from(2_u16)],
        line_spatial: LineSpatialFilter::Any,
        tests: Vec::new(),
        edges: vec![StructuralEdge {
            navigation: Navigation::Ancestor,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits::from(1_u16)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        }],
        capture: CaptureMode::Project,
    };
    let facts =
        InvertTreeFacts::from((&shape, &[][..], Count(3), &vocab, MultiValuedFields::EMPTY));
    assert_eq!(facts.nodes[0].pure_node, InvertNodeShape::PureNode);
    assert_eq!(facts.nodes[0].grammar_root, InvertRootStatus::NonRoot);
    assert_eq!(facts.nodes[0].exports, InvertPresence::Yes);
    assert_eq!(facts.edges[0].upward_kind, UpwardStepKind::Ancestor);
}

#[test]
fn tracks_direct_field_child_and_condition_selectivity_separately_from_child_scans() {
    let vocab_raw = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "container", "entry", "leaf"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let vocab = InvertVocabIndex::from(&vocab_raw);

    let shape = StructuralMatch {
        element: MatchElement::Node,
        kinds: vec![KindBits::from(2_u16)],
        line_spatial: LineSpatialFilter::Any,
        tests: Vec::new(),
        edges: vec![
            StructuralEdge {
                navigation: Navigation::Field(FieldCode(1)),
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    element: MatchElement::Node,
                    kinds: vec![KindBits::from(3_u16)],
                    line_spatial: LineSpatialFilter::Any,
                    tests: Vec::new(),
                    edges: Vec::new(),
                    capture: CaptureMode::Operand(Count(1)),
                },
            },
            StructuralEdge {
                navigation: Navigation::Parent,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    element: MatchElement::Node,
                    kinds: vec![KindBits::from(1_u16)],
                    line_spatial: LineSpatialFilter::Any,
                    tests: Vec::new(),
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            element: MatchElement::Node,
                            kinds: vec![KindBits::from(2_u16)],
                            line_spatial: LineSpatialFilter::Any,
                            tests: vec![StructuralTest::Source(WordText::from("type"))],
                            edges: Vec::new(),
                            capture: CaptureMode::Local,
                        },
                    }],
                    capture: CaptureMode::Local,
                },
            },
        ],
        capture: CaptureMode::Project,
    };

    let conds = [MatchCondition {
        left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
        comparison: Comparison::Equal,
        right: MatchValue::Bytes(WordText::from("example")),
    }];
    let facts = InvertTreeFacts::from((
        &shape,
        conds.as_slice(),
        Count(4),
        &vocab,
        MultiValuedFields::EMPTY,
    ));

    // Root inherits depth-1 direct Field selectivity from slot 1 condition.
    assert_eq!(facts.nodes[0].narrow_self, InvertPresence::No);
    assert_eq!(facts.nodes[0].narrow_field_depth, NarrowFieldDepth::Field1);
    assert_eq!(facts.nodes[0].narrow_leaf, InvertPresence::Yes);

    // Parent container only has a Child scan (`has entry where text = "type"`), NOT a direct/field filter.
    let parent_id = facts.edges[1].target_id.0;
    assert_eq!(facts.nodes[parent_id].narrow_self, InvertPresence::No);
    assert_eq!(
        facts.nodes[parent_id].narrow_single_field_depth,
        NarrowFieldDepth::None
    );
    assert_eq!(
        facts.nodes[parent_id].has_multi_fan_out,
        InvertPresence::Yes
    );
}
