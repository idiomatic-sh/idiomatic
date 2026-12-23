//! Literal compatibility depends on both peers.
use super::schema::{
    BindingAccess, BindingState, CharacterEscape, CommentDemand, Compatibility, Disposition,
    ExpressionKey, FactValue, FloatPrecision, FlowEdge, FlowEnd, LiteralKey, PatternClass,
    PatternReference, PatternSequence, PatternStatus, SyntaxItemKey, SyntaxValue,
};
use super::schema::{StreamCount, StreamTotals};
use crate::MeasurementCount;

#[test]
fn inferred_precision_rounds_independently_for_each_peer() {
    let key = |literal| ExpressionKey {
        shape: "value".into(),
        literals: Box::new([literal]),
    };
    let inferred = key(LiteralKey::Inferred(7, 3));
    for peer in [key(LiteralKey::Single(3)), key(LiteralKey::Double(7))] {
        assert_eq!(
            Compatibility::from((&inferred, &peer)),
            Compatibility::Compatible
        );
        assert_eq!(
            Compatibility::from((&peer, &inferred)),
            Compatibility::Compatible
        );
    }
    assert_eq!(
        Compatibility::from((&inferred, &key(LiteralKey::Double(3)))),
        Compatibility::Distinct
    );
}

/// Each pattern must be irrefutable. A new variant makes the test fail to compile.
#[test]
fn syntax_value_surface_is_frozen() {
    let (SyntaxValue::Absent
    | SyntaxValue::Number(_)
    | SyntaxValue::Text(_)
    | SyntaxValue::PatternStatus(_)
    | SyntaxValue::BindingState(_)
    | SyntaxValue::BindingAccess(_)
    | SyntaxValue::Expression(_)
    | SyntaxValue::FloatOrder { .. }
    | SyntaxValue::Items(_)) = SyntaxValue::Absent;
    let (SyntaxItemKey::Text(_)
    | SyntaxItemKey::PatternIssue(_)
    | SyntaxItemKey::PatternReference(_)
    | SyntaxItemKey::PatternSequence(_)
    | SyntaxItemKey::PatternClass(_)
    | SyntaxItemKey::PatternCharacter { .. }) = SyntaxItemKey::PatternClass(PatternClass::Empty);
    let (FloatPrecision::Single | FloatPrecision::Double | FloatPrecision::Inferred(_)) =
        FloatPrecision::Single;
    let (LiteralKey::Integer(_)
    | LiteralKey::Single(_)
    | LiteralKey::Double(_)
    | LiteralKey::Inferred(_, _)) = LiteralKey::Single(0);
    let (Compatibility::Compatible | Compatibility::Distinct) = Compatibility::Compatible;
    let (FactValue::Pending | FactValue::Ready(_)) = FactValue::Pending;
    let (Disposition::Publish | Disposition::Suppress) = Disposition::Publish;
    let (CommentDemand::Dormant | CommentDemand::Requested) = CommentDemand::Dormant;
}

#[test]
fn pattern_domains_are_frozen() {
    let (PatternStatus::Valid | PatternStatus::Malformed | PatternStatus::MalformedFlags) =
        PatternStatus::Valid;
    let (PatternReference::Nested
    | PatternReference::Disjunctive
    | PatternReference::Negated
    | PatternReference::Backward
    | PatternReference::Forward
    | PatternReference::Preceding) = PatternReference::Nested;
    let (PatternSequence::SurrogatePair
    | PatternSequence::CombiningMark
    | PatternSequence::EmojiModifier
    | PatternSequence::RegionalIndicator
    | PatternSequence::JoinedCluster) = PatternSequence::CombiningMark;
    let (PatternClass::Empty | PatternClass::Populated | PatternClass::Negated) =
        PatternClass::Empty;
    let (CharacterEscape::Literal
    | CharacterEscape::Control
    | CharacterEscape::Hex
    | CharacterEscape::Unicode
    | CharacterEscape::Octal(_)
    | CharacterEscape::Escaped) = CharacterEscape::Literal;
}

#[test]
fn binding_domains_are_frozen() {
    let (BindingState::Builtin
    | BindingState::Unbound
    | BindingState::UniqueDeclaration
    | BindingState::AlternativeDeclarations) = BindingState::Builtin;
    let (BindingAccess::Read
    | BindingAccess::Write
    | BindingAccess::ReadWrite
    | BindingAccess::Type
    | BindingAccess::Declaration) = BindingAccess::Read;
}

#[test]
fn flow_edge_and_end_domains_are_frozen() {
    let (FlowEdge::Control | FlowEdge::Exception) = FlowEdge::Control;
    let (FlowEnd::Open | FlowEnd::Implicit | FlowEnd::Empty | FlowEnd::Value | FlowEnd::Throw) =
        FlowEnd::Open;
}

#[test]
fn stream_counts_keep_distinct_names_and_zero_values() {
    let totals = StreamTotals {
        lexemes_scanned: 9,
        tokens_delivered: 3,
        subtrees_skipped: 0,
    };
    for (event, name, value) in [
        (
            StreamCount::LexemesScanned(totals.lexemes_scanned),
            "lexemes_scanned",
            9,
        ),
        (
            StreamCount::TokensDelivered(totals.tokens_delivered),
            "tokens_delivered",
            3,
        ),
        (
            StreamCount::SubtreesSkipped(totals.subtrees_skipped),
            "subtrees_skipped",
            0,
        ),
    ] {
        let count = MeasurementCount::from(event);
        assert_eq!(<&str>::from(count.name), name);
        assert_eq!(u64::from(count.value), value);
    }
}
