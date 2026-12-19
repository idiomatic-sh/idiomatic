//! Unit cases for `PatternsService`.
use super::interface::PatternChildRowsServicePort as _;
use super::interface::PatternParseRowsServicePort as _;
use super::interface::PatternSyntaxRowsServicePort as _;
use super::interface::PatternsServicePort;
use super::types::PatternRole;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{
    CarrierFacts, PatternElementFact, PatternFacts, PatternFlagStatus, PatternFlagText,
    PatternNesting, PatternParentKind,
};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::PatternNode;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use fixture::Element::Branch;
use ryo_language::ByteSpan;
use ryo_language::ChildOrdinal;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::PatternChildRow;
use ryo_language::PatternParseRow;
use ryo_language::PatternSyntaxRow;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TreesServicePort as FileTrees;

type Input = (PatternParentKind, ChildOrdinal);
type Value = PatternRole;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("non_range_parent_uses_body_role"),
        word: Word::Succeeds,
        input: || (PatternParentKind::Other, ChildOrdinal::from(0_u32)),
        expect: Expect::Value(PatternRole::Body),
    },
    Case {
        name: CaseName("range_first_child_uses_min_role"),
        word: Word::Succeeds,
        input: || (PatternParentKind::Range, ChildOrdinal::from(0_u32)),
        expect: Expect::Value(PatternRole::Min),
    },
    Case {
        name: CaseName("range_second_child_uses_max_role"),
        word: Word::Succeeds,
        input: || (PatternParentKind::Range, ChildOrdinal::from(1_u32)),
        expect: Expect::Value(PatternRole::Max),
    },
];

fn subject(
    service: &impl PatternsServicePort,
    (parent_kind, ordinal): (PatternParentKind, ChildOrdinal),
) -> PatternRole {
    let element = PatternElementFact {
        id: Position::from(10_u32),
        carrier: Position::from(0_u32),
        parent: Position::from(9_u32),
        kind: PatternNode::Character,
        span: ByteSpan {
            start: Offset::from(1_u32),
            end: Offset::from(2_u32),
        },
        value: Integer::from(97_i64),
        ordinal,
        nesting: PatternNesting::Nested,
        parent_kind,
    };
    service.role(&element)
}

#[test]
fn succeeds() {
    let (views, syntax) = crate::fixtures::contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Check the carrier, the range endpoint and its relationship.
fn check<Provider>(service: &Provider)
where
    Provider: PatternsServicePort,
{
    let mut tree = fixture::sample(b"/[a-z]/i", &[Branch(Node::Literal, 0, 8, &[])]);
    let mut input = tree.file();
    let element = PatternElementFact {
        id: 0xc000_0001_u32.into(),
        carrier: 1_u32.into(),
        parent: 0xc000_0000_u32.into(),
        ordinal: 0_u32.into(),
        kind: PatternNode::Character,
        span: fixture::span(2, 3),
        value: 97_i64.into(),
        nesting: PatternNesting::Nested,
        parent_kind: PatternParentKind::Range,
    };
    let patterns = PatternFacts {
        carriers: vec![CarrierFacts {
            host: 1_u32.into(),
            flags: PatternFlagText("i".to_owned()),
            refusal: None,
            flag_status: PatternFlagStatus::default(),
            place: None,
        }],
        elements: vec![element],
    };
    input.patterns = Some(&patterns);
    let mut words = fixture::dictionary(QuietKit, &["i", "parsed", "character", "a", "min"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);
    assert_eq!(service.text(&input, &mut sink, &element), 3_u32.into());
    assert_eq!(service.role(&element), PatternRole::Min);
    assert_eq!(service.field(&mut sink, &element), 4_u32.into());
    let mut pattern_parse_out = fixture::rows([]);
    let pattern_parse_expected = fixture::rows([PatternParseRow {
        file: 0_u32.into(),
        carrier: 1_u64.into(),
        flags: 0_u32.into(),
        outcome: 1_u32.into(),
        error: Symbol::NO_SYMBOL,
        span: fixture::span(0, 8),
    }]);
    assert_ne!(pattern_parse_out, pattern_parse_expected);
    Provider::PatternParseRows::from((service, &mut pattern_parse_out))
        .pattern_parse_rows(&input, &mut words);
    assert_eq!(pattern_parse_out, pattern_parse_expected);
    let mut pattern_syntax_out = fixture::rows([]);
    let pattern_syntax_expected = fixture::rows([PatternSyntaxRow {
        file: 0_u32.into(),
        id: 0xc000_0001_u64.into(),
        carrier: 1_u64.into(),
        kind: 2_u32.into(),
        text: 3_u32.into(),
        value: 97_i64.into(),
        span: fixture::span(2, 3),
    }]);
    assert_ne!(pattern_syntax_out, pattern_syntax_expected);
    Provider::PatternSyntaxRows::from((service, &mut pattern_syntax_out))
        .pattern_syntax_rows(&input, &mut words);
    assert_eq!(pattern_syntax_out, pattern_syntax_expected);
    let mut pattern_child_out = fixture::rows([]);
    let pattern_child_expected = fixture::rows([PatternChildRow {
        file: 0_u32.into(),
        parent: 0xc000_0000_u64.into(),
        child: 0xc000_0001_u64.into(),
        ordinal: 0_i64.into(),
        field: 4_u32.into(),
    }]);
    assert_ne!(pattern_child_out, pattern_child_expected);
    Provider::PatternChildRows::from((service, &mut pattern_child_out))
        .pattern_child_rows(&input, &mut words);
    assert_eq!(pattern_child_out, pattern_child_expected);
}
