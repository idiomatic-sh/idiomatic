//! Literal compatibility depends on both peers.
use super::schema::{
    BINDING_ACCESS_COUNT, BINDING_STATE_COUNT, BindingAccess, BindingState, CharacterEscape,
    CommentDemand, Compatibility, ExpressionKey, ExpressionKeyPair, FloatOrderValue,
    FloatPrecision, FlowEdge, FlowEnd, FlowKind, IntOrderInput, LiteralKey, OrderSign, ParsedEnum,
    PatternClass, PatternReference, PatternSequence, PatternStatus, SignedIntOrder, StreamCount,
    StreamTotals, SyntaxItemKey, SyntaxValue,
};
use crate::{
    FlowOperator, FlowOperatorSpelling, KindBits, MeasurementCount, NameText,
    OptionalFlowOperatorSpelling, UnknownFlowOperator,
};

#[test]
fn inferred_precision_rounds_independently_for_each_peer() {
    let key = |literal| ExpressionKey {
        shape: "value".into(),
        literals: Box::new([literal]),
    };
    let inferred = key(LiteralKey::Inferred(7, 3));
    for peer in [key(LiteralKey::Single(3)), key(LiteralKey::Double(7))] {
        assert_eq!(
            Compatibility::from(ExpressionKeyPair {
                left: &inferred,
                right: &peer,
            }),
            Compatibility::Compatible
        );
        assert_eq!(
            Compatibility::from(ExpressionKeyPair {
                left: &peer,
                right: &inferred,
            }),
            Compatibility::Compatible
        );
    }
    let mismatched = key(LiteralKey::Double(3));
    assert_eq!(
        Compatibility::from(ExpressionKeyPair {
            left: &inferred,
            right: &mismatched,
        }),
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
    let (FlowKind::Transparent | FlowKind::Kind(_)) = FlowKind::Transparent;
    assert_eq!(
        FlowKind::from(KindBits::from(42_u16)),
        FlowKind::Kind(KindBits::from(42_u16))
    );
}

#[test]
fn flow_operator_domain_is_closed_and_round_trips() {
    let all = [
        FlowOperator::LogicalOr,
        FlowOperator::LogicalAnd,
        FlowOperator::NullishCoalescing,
        FlowOperator::Equal,
        FlowOperator::NotEqual,
        FlowOperator::StrictEqual,
        FlowOperator::StrictNotEqual,
        FlowOperator::Less,
        FlowOperator::LessEqual,
        FlowOperator::Greater,
        FlowOperator::GreaterEqual,
        FlowOperator::Add,
        FlowOperator::Sub,
        FlowOperator::Mul,
        FlowOperator::Div,
        FlowOperator::Rem,
        FlowOperator::Exp,
        FlowOperator::BitAnd,
        FlowOperator::BitOr,
        FlowOperator::BitXor,
        FlowOperator::ShiftLeft,
        FlowOperator::ShiftRight,
        FlowOperator::UnsignedShiftRight,
        FlowOperator::In,
        FlowOperator::Instanceof,
        FlowOperator::Assign,
        FlowOperator::AddAssign,
        FlowOperator::SubAssign,
        FlowOperator::MulAssign,
        FlowOperator::DivAssign,
        FlowOperator::RemAssign,
        FlowOperator::ExpAssign,
        FlowOperator::ShiftLeftAssign,
        FlowOperator::ShiftRightAssign,
        FlowOperator::UnsignedShiftRightAssign,
        FlowOperator::BitAndAssign,
        FlowOperator::BitOrAssign,
        FlowOperator::BitXorAssign,
        FlowOperator::LogicalOrAssign,
        FlowOperator::LogicalAndAssign,
        FlowOperator::NullishCoalescingAssign,
        FlowOperator::Not,
        FlowOperator::BitNot,
        FlowOperator::Typeof,
        FlowOperator::Void,
        FlowOperator::Delete,
        FlowOperator::Increment,
        FlowOperator::Decrement,
    ];
    assert_eq!(
        FlowOperatorSpelling::from(FlowOperator::Absent).as_ref(),
        ""
    );
    assert_eq!(
        FlowOperator::try_from(OptionalFlowOperatorSpelling::from("")),
        Ok(FlowOperator::Absent)
    );
    assert_eq!(
        FlowOperator::try_from(FlowOperatorSpelling::from("")),
        Err(UnknownFlowOperator)
    );
    assert_eq!(
        FlowOperator::try_from(OptionalFlowOperatorSpelling::from("arbitrary")),
        Err(UnknownFlowOperator)
    );
    assert_eq!(
        FlowOperator::try_from(FlowOperatorSpelling::from("arbitrary")),
        Err(UnknownFlowOperator)
    );
    for op in all {
        let spelling = FlowOperatorSpelling::from(op);
        assert_ne!(spelling.as_ref(), "");
        assert_eq!(
            FlowOperator::try_from(OptionalFlowOperatorSpelling::from(spelling.as_ref())),
            Ok(op)
        );
        assert_eq!(FlowOperator::try_from(spelling), Ok(op));
    }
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

#[test]
fn binding_state_round_trips_and_dense_indices_are_contiguous() {
    let all = [
        (BindingState::Builtin, "builtin", 0_usize),
        (BindingState::Unbound, "unbound", 1_usize),
        (
            BindingState::UniqueDeclaration,
            "unique-declaration",
            2_usize,
        ),
        (
            BindingState::AlternativeDeclarations,
            "alternative-declarations",
            3_usize,
        ),
    ];
    assert_eq!(BINDING_STATE_COUNT, all.len());
    for (variant, spelling, idx) in all {
        assert_eq!(<&str>::from(variant), spelling);
        assert_eq!(<&str>::from(NameText::from(variant)), spelling);
        assert_eq!(usize::from(variant), idx);
        assert_eq!(
            ParsedEnum::<BindingState>::from(spelling.as_bytes()),
            ParsedEnum::Matched(variant)
        );
    }
    for unknown in [b"".as_slice(), b"Builtin", b"unknown", b"read"] {
        assert_eq!(
            ParsedEnum::<BindingState>::from(unknown),
            ParsedEnum::Unknown
        );
    }
}

#[test]
fn binding_access_round_trips_and_dense_indices_are_contiguous() {
    let all = [
        (BindingAccess::Read, "read", 0_usize),
        (BindingAccess::Write, "write", 1_usize),
        (BindingAccess::ReadWrite, "read-write", 2_usize),
        (BindingAccess::Type, "type", 3_usize),
        (BindingAccess::Declaration, "declaration", 4_usize),
    ];
    assert_eq!(BINDING_ACCESS_COUNT, all.len());
    for (variant, spelling, idx) in all {
        assert_eq!(<&str>::from(variant), spelling);
        assert_eq!(<&str>::from(NameText::from(variant)), spelling);
        assert_eq!(usize::from(variant), idx);
        assert_eq!(
            ParsedEnum::<BindingAccess>::from(spelling.as_bytes()),
            ParsedEnum::Matched(variant)
        );
    }
    for unknown in [b"".as_slice(), b"Read", b"unknown", b"builtin"] {
        assert_eq!(
            ParsedEnum::<BindingAccess>::from(unknown),
            ParsedEnum::Unknown
        );
    }
}

fn expect_order_text(value: SyntaxValue) -> String {
    let SyntaxValue::Text(text) = value else {
        panic!("expected SyntaxValue::Text, got {value:?}");
    };
    text.into_string()
}

#[test]
fn encode_int_and_i128_order_preserve_total_order_and_normalize_zero() {
    assert_eq!(
        SyntaxValue::from(IntOrderInput {
            sign: OrderSign::Negative,
            magnitude: 0_u128,
        }),
        SyntaxValue::from(IntOrderInput {
            sign: OrderSign::NonNegative,
            magnitude: 0_u128,
        })
    );
    assert_eq!(
        SyntaxValue::from(IntOrderInput {
            sign: OrderSign::NonNegative,
            magnitude: 0_u128,
        }),
        SyntaxValue::from(SignedIntOrder(0))
    );
    assert_eq!(
        expect_order_text(SyntaxValue::from(SignedIntOrder(i128::MIN))),
        "i07fffffffffffffffffffffffffffffff"
    );
    assert_eq!(
        expect_order_text(SyntaxValue::from(SignedIntOrder(-1))),
        "i0fffffffffffffffffffffffffffffffe"
    );
    assert_eq!(
        expect_order_text(SyntaxValue::from(SignedIntOrder(0))),
        "i100000000000000000000000000000000"
    );
    assert_eq!(
        expect_order_text(SyntaxValue::from(SignedIntOrder(1))),
        "i100000000000000000000000000000001"
    );
    assert_eq!(
        expect_order_text(SyntaxValue::from(SignedIntOrder(i128::MAX))),
        "i17fffffffffffffffffffffffffffffff"
    );

    let ordered = [
        expect_order_text(SyntaxValue::from(IntOrderInput {
            sign: OrderSign::Negative,
            magnitude: u128::MAX,
        })),
        expect_order_text(SyntaxValue::from(SignedIntOrder(i128::MIN))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(-1_000))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(-2))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(-1))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(0))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(1))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(2))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(1_000))),
        expect_order_text(SyntaxValue::from(SignedIntOrder(i128::MAX))),
        expect_order_text(SyntaxValue::from(IntOrderInput {
            sign: OrderSign::NonNegative,
            magnitude: u128::MAX,
        })),
    ];
    for [left, right] in ordered.array_windows::<2>() {
        assert!(left < right, "expected {left} < {right}");
        assert_eq!(left.len(), 34);
    }
    assert_eq!(ordered[ordered.len() - 1].len(), 34);
}

#[test]
fn encode_float_order_normalizes_neg_zero_handles_nan_and_preserves_order() {
    assert_eq!(
        SyntaxValue::from(FloatOrderValue(f64::NAN)),
        SyntaxValue::Absent
    );
    assert_eq!(
        SyntaxValue::from(FloatOrderValue(-f64::NAN)),
        SyntaxValue::Absent
    );
    assert_eq!(
        SyntaxValue::from(FloatOrderValue(-0.0_f64)),
        SyntaxValue::from(FloatOrderValue(0.0_f64)),
        "-0.0 must normalize to +0.0"
    );
    assert_eq!(
        expect_order_text(SyntaxValue::from(FloatOrderValue(0.0_f64))),
        "f8000000000000000"
    );

    let ordered = [
        expect_order_text(SyntaxValue::from(FloatOrderValue(f64::NEG_INFINITY))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(-f64::MAX))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(-1.0_f64))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(-f64::MIN_POSITIVE))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(-0.0_f64))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(f64::MIN_POSITIVE))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(1.0_f64))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(f64::MAX))),
        expect_order_text(SyntaxValue::from(FloatOrderValue(f64::INFINITY))),
    ];
    for [left, right] in ordered.array_windows::<2>() {
        assert!(left < right, "expected {left} < {right}");
        assert_eq!(left.len(), 17);
    }
    assert_eq!(ordered[ordered.len() - 1].len(), 17);
}
