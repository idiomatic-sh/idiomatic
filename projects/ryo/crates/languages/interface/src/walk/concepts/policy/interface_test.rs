//! Policy decisions observe the projected range.
use super::interface::PolicyServicePort;
use crate::author::types::ByteSlice;
use crate::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use crate::walk::concepts::syntax_stream::schema::{Disposition, SuppressionRequest};
use crate::{ByteSpan, SuppressionKind};
struct DocumentGrammar;

impl PolicyServicePort for DocumentGrammar {
    type Facts = usize;
    fn prepare(&self, source: ByteSlice<'_>, _annotations: &[ScopedAnnotation], facts: &mut usize) {
        *facts = <&[u8]>::from(source).len();
    }
    fn decide(&self, facts: &usize, request: SuppressionRequest<'_>) -> Disposition {
        let SuppressionKind::Attributes = request.kind;
        if <&str>::from(request.argument) == "document"
            && usize::try_from(u32::from(request.span.end)) == Ok(*facts)
        {
            Disposition::Suppress
        } else {
            Disposition::Publish
        }
    }
}
#[test]
fn policy_observes_the_projected_span() {
    let grammar = DocumentGrammar;
    let source = b"abc".as_slice().into();
    let mut facts = 0;
    grammar.prepare(source, &[], &mut facts);
    let request = SuppressionRequest {
        kind: SuppressionKind::Attributes,
        argument: "document".into(),
        span: ByteSpan {
            start: 0_u32.into(),
            end: 3_u32.into(),
        },
    };
    assert_eq!(grammar.decide(&facts, request), Disposition::Suppress);
    assert_eq!(
        grammar.decide(
            &facts,
            SuppressionRequest {
                argument: "other".into(),
                ..request
            }
        ),
        Disposition::Publish
    );
}
