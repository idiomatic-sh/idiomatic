//! Pure language-fact schema tests.

use super::schema::{NodeFacts, OperatorTag, SyntaxToken, TokenSignificance};
use crate::{ByteSpan, FieldCode, KindBits};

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
        span: ByteSpan {
            start: 12_u32.into(),
            end: 15_u32.into(),
        },
        significance: TokenSignificance::Significant,
    };
    let trivia = SyntaxToken {
        kind: KindBits(10),
        span: ByteSpan {
            start: 10_u32.into(),
            end: 12_u32.into(),
        },
        significance: TokenSignificance::Trivia,
    };
    assert_eq!(facts.kind, KindBits(4));
    assert_eq!(facts.field, FieldCode(2));
    assert_eq!(facts.tag, OperatorTag::Kind(KindBits(7)));
    assert_eq!(OperatorTag::default(), OperatorTag::Absent);
    assert_eq!(token.significance, TokenSignificance::Significant);
    assert_eq!(trivia.significance, TokenSignificance::Trivia);
}
