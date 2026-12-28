//! Pure language-fact schema tests.

use super::schema::{
    AbsentNodeMask, BindingNodeFilter, DirectiveEffect, DirectiveTarget, FileSemanticSummary,
    KindMask, MaskAvailability, NodeFacts, OperatorTag, ScopedDirective, SemanticSummaryMask,
    SyntaxToken, TokenKindMasks, TokenSelection, TokenSignificance,
};
use crate::{ByteSpan, FieldCode, Flag, KindBits};

#[test]
fn node_facts_and_syntax_token_preserve_typed_fields() {
    let facts = NodeFacts {
        kind: KindBits(4),
        field: FieldCode(2),
        tag: OperatorTag::Kind(KindBits(7)),
        span: ByteSpan {
            start: 10_u32.into(),
            end: 20_u32.into(),
        },
    };
    let token = SyntaxToken {
        kind: KindBits(9),
        field: FieldCode(3),
        span: ByteSpan {
            start: 12_u32.into(),
            end: 15_u32.into(),
        },
        significance: TokenSignificance::Significant,
    };
    let trivia = SyntaxToken {
        kind: KindBits(10),
        field: FieldCode::NO_FIELD,
        span: ByteSpan {
            start: 10_u32.into(),
            end: 12_u32.into(),
        },
        significance: TokenSignificance::Trivia,
    };
    assert_eq!(facts.kind, KindBits(4));
    assert_eq!(facts.field, FieldCode(2));
    assert_eq!(facts.tag, OperatorTag::Kind(KindBits(7)));
    assert_ne!(OperatorTag::Absent, OperatorTag::Kind(KindBits(7)));
    assert_eq!(token.field, FieldCode(3));
    assert_eq!(token.significance, TokenSignificance::Significant);
    assert_eq!(trivia.significance, TokenSignificance::Trivia);
    assert_eq!(AbsentNodeMask::Unsupported, AbsentNodeMask::Unsupported);
    assert_ne!(
        AbsentNodeMask::Supported(KindMask::EMPTY),
        AbsentNodeMask::Unsupported
    );
    assert_eq!(
        TokenKindMasks::UNSUPPORTED.availability,
        MaskAvailability::Unsupported
    );
    assert_eq!(
        TokenKindMasks::supported(KindMask::EMPTY, KindMask::EMPTY).availability,
        MaskAvailability::Supported
    );
}

#[test]
fn token_selection_accepts_filters_by_kind_and_significance() {
    let ident = KindBits(3);
    let comment = KindBits(12);
    let mut mask = KindMask::EMPTY;
    mask.extend([comment]);

    assert_eq!(
        TokenSelection::All.accepts(ident, TokenSignificance::Significant),
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::All.accepts(comment, TokenSignificance::Trivia),
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::SignificantOnly.accepts(ident, TokenSignificance::Significant),
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::SignificantOnly.accepts(comment, TokenSignificance::Trivia),
        Flag::Lowered
    );
    assert_eq!(
        TokenSelection::Only(mask).accepts(ident, TokenSignificance::Significant),
        Flag::Lowered
    );
    assert_eq!(
        TokenSelection::Only(mask).accepts(comment, TokenSignificance::Trivia),
        Flag::Raised
    );
}

#[test]
fn scoped_directives_and_semantic_summary_contracts() {
    let directive = ScopedDirective {
        scope: ByteSpan {
            start: 4_u32.into(),
            end: 20_u32.into(),
        },
        target: DirectiveTarget::Named(String::from("dead_code")),
        effect: DirectiveEffect::Suppress,
    };
    assert_eq!(directive.effect, DirectiveEffect::Suppress);
    assert_ne!(directive.target, DirectiveTarget::AllWarnings);
    let (DirectiveEffect::Suppress | DirectiveEffect::Warn | DirectiveEffect::Deny) =
        directive.effect;
    let (DirectiveTarget::Named(_) | DirectiveTarget::AllWarnings) = DirectiveTarget::AllWarnings;

    assert_eq!(SemanticSummaryMask::EMPTY.is_empty(), Flag::Raised);
    assert_eq!(SemanticSummaryMask::EMPTY.bits(), 0_u32);
    let all_flags = [
        (SemanticSummaryMask::HAS_ZERO_READ_BINDING, 1_u32 << 0_u32),
        (
            SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING,
            1_u32 << 1_u32,
        ),
        (SemanticSummaryMask::HAS_SINGLE_READ_BINDING, 1_u32 << 2_u32),
        (SemanticSummaryMask::HAS_UNBOUND_NAME, 1_u32 << 3_u32),
        (SemanticSummaryMask::HAS_ALT_DECL_BINDING, 1_u32 << 4_u32),
        (SemanticSummaryMask::HAS_SHADOWED_BINDING, 1_u32 << 5_u32),
        (SemanticSummaryMask::HAS_UNREACHABLE_FLOW, 1_u32 << 6_u32),
        (SemanticSummaryMask::HAS_IMPLICIT_RETURN, 1_u32 << 7_u32),
        (SemanticSummaryMask::HAS_WRITE_WITHOUT_READ, 1_u32 << 8_u32),
    ];
    let mut combined = SemanticSummaryMask::EMPTY;
    for (flag, expected_bit) in all_flags {
        assert_eq!(flag.bits(), expected_bit);
        assert_eq!(flag.is_empty(), Flag::Lowered);
        combined = combined.with(flag);
    }
    assert_eq!(combined.bits(), (1_u32 << 9_u32) - 1_u32);
    let pair =
        SemanticSummaryMask::HAS_ZERO_READ_BINDING.union(SemanticSummaryMask::HAS_UNREACHABLE_FLOW);
    assert_eq!(combined.contains(pair), Flag::Raised);
    assert_eq!(
        pair.contains(SemanticSummaryMask::HAS_SHADOWED_BINDING),
        Flag::Lowered
    );
    assert_eq!(
        pair.intersects(SemanticSummaryMask::HAS_UNREACHABLE_FLOW),
        Flag::Raised
    );
    assert_eq!(
        pair.intersects(SemanticSummaryMask::HAS_SHADOWED_BINDING),
        Flag::Lowered
    );

    assert_ne!(
        FileSemanticSummary::Unsupported,
        FileSemanticSummary::Supported(pair)
    );
    let (BindingNodeFilter::ZeroRead
    | BindingNodeFilter::ZeroValueRead
    | BindingNodeFilter::SingleRead
    | BindingNodeFilter::Unbound
    | BindingNodeFilter::AlternativeDeclarations
    | BindingNodeFilter::Shadowed
    | BindingNodeFilter::WriteWithoutRead
    | BindingNodeFilter::AllBindings) = BindingNodeFilter::AllBindings;
}
