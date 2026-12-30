//! Pure language-fact schema tests.

use super::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, DirectiveEffect, DirectiveTarget,
    FileSemanticSummary, KindMask, MaskAvailability, NodeFacts, NodeList, OperatorTag,
    SEMANTIC_SUMMARY_EMPTY, SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
    SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN, SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
    SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING, SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
    SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW, SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
    ScopedDirective, ScopedDirectiveList, SyntaxFactBytes, SyntaxFactBytesView,
    SyntaxFactOwnedBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenProbe, TokenSelection,
    TokenSignificance,
};
use crate::author::types::ByteSlice;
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
        TokenSelection::All[TokenProbe {
            kind: ident,
            significance: TokenSignificance::Significant,
        }],
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::All[TokenProbe {
            kind: comment,
            significance: TokenSignificance::Trivia,
        }],
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::SignificantOnly[TokenProbe {
            kind: ident,
            significance: TokenSignificance::Significant,
        }],
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::SignificantOnly[TokenProbe {
            kind: comment,
            significance: TokenSignificance::Trivia,
        }],
        Flag::Lowered
    );
    assert_eq!(
        TokenSelection::Only(mask)[TokenProbe {
            kind: ident,
            significance: TokenSignificance::Significant,
        }],
        Flag::Lowered
    );
    assert_eq!(
        TokenSelection::Only(mask)[TokenProbe {
            kind: comment,
            significance: TokenSignificance::Trivia,
        }],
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

    assert_eq!(u32::from(SEMANTIC_SUMMARY_EMPTY), 0_u32);
    let all_flags = [
        (SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, 1_u32 << 0_u32),
        (SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING, 1_u32 << 1_u32),
        (SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING, 1_u32 << 2_u32),
        (SEMANTIC_SUMMARY_HAS_UNBOUND_NAME, 1_u32 << 3_u32),
        (SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING, 1_u32 << 4_u32),
        (SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING, 1_u32 << 5_u32),
        (SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW, 1_u32 << 6_u32),
        (SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN, 1_u32 << 7_u32),
        (SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ, 1_u32 << 8_u32),
    ];
    let mut combined = SEMANTIC_SUMMARY_EMPTY;
    for (flag, expected_bit) in all_flags {
        assert_eq!(u32::from(flag), expected_bit);
        assert_ne!(flag, SEMANTIC_SUMMARY_EMPTY);
        combined |= flag;
    }
    assert_eq!(u32::from(combined), (1_u32 << 9_u32) - 1_u32);
    let pair = SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING | SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW;
    assert_eq!(combined & pair, pair);
    assert_ne!(
        pair & SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
        SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING
    );
    assert_ne!(
        pair & SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW,
        SEMANTIC_SUMMARY_EMPTY
    );
    assert_eq!(
        pair & SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
        SEMANTIC_SUMMARY_EMPTY
    );
    let mut narrowed = combined;
    narrowed &= pair;
    assert_eq!(narrowed, pair);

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

#[test]
fn fact_bytes_variants_project_to_borrowed_views() {
    let borrowed = SyntaxFactBytes::Borrowed(ByteSlice::from(b"alpha".as_slice()));
    let text = SyntaxFactBytes::Text("beta".into());
    let owned = SyntaxFactBytes::Owned(SyntaxFactOwnedBytes(b"gamma".as_slice().into()));
    let absent = SyntaxFactBytes::Absent;
    assert_eq!(
        SyntaxFactBytesView::from(&borrowed),
        SyntaxFactBytesView::Bytes(ByteSlice::from(b"alpha".as_slice()))
    );
    assert_eq!(
        SyntaxFactBytesView::from(&text),
        SyntaxFactBytesView::Bytes(ByteSlice::from(b"beta".as_slice()))
    );
    assert_eq!(
        SyntaxFactBytesView::from(&owned),
        SyntaxFactBytesView::Bytes(ByteSlice::from(b"gamma".as_slice()))
    );
    assert_eq!(
        SyntaxFactBytesView::from(&absent),
        SyntaxFactBytesView::Absent
    );
    assert_eq!(owned_as_slice(&owned), b"gamma");
}

fn owned_as_slice<'a>(value: &'a SyntaxFactBytes<'a>) -> &'a [u8] {
    match value {
        SyntaxFactBytes::Owned(bytes) => bytes.as_ref(),
        SyntaxFactBytes::Borrowed(_) | SyntaxFactBytes::Text(_) | SyntaxFactBytes::Absent => b"",
    }
}

#[test]
fn domain_list_newtypes_preserve_elements() {
    let span = ByteSpan {
        start: 1_u32.into(),
        end: 4_u32.into(),
    };
    let nodes = NodeList(vec![KindBits(1_u16)]);
    let tokens = SyntaxTokenList(vec![SyntaxToken {
        kind: KindBits(2_u16),
        field: FieldCode::NO_FIELD,
        span,
        significance: TokenSignificance::Significant,
    }]);
    let diagnostics = DiagnosticSpanList(vec![span]);
    let directives = ScopedDirectiveList(vec![ScopedDirective {
        scope: span,
        target: DirectiveTarget::AllWarnings,
        effect: DirectiveEffect::Suppress,
    }]);
    assert_eq!(nodes.0.len(), 1_usize);
    assert_eq!(tokens.0.len(), 1_usize);
    assert_eq!(diagnostics.0, vec![span]);
    assert_eq!(directives.0.len(), 1_usize);
}
