//! A worker borrows one output for multiple independent grammar visits.
use super::interface::SyntaxStreamServicePort;
use super::schema::SyntaxValue;
use crate::SyntaxProperty;
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use crate::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use crate::walk::concepts::syntax_visit::schema::SyntaxNode;
use crate::{KindBits, SyntaxAcceptance, TokenDemand};

struct DocumentGrammar(u32);
struct DocumentSession<'a, Sink>(&'a DocumentGrammar, &'a mut Sink);

impl SyntaxStreamServicePort for DocumentGrammar {
    type Session<'a, Sink: SyntaxVisitServicePort + 'a> = DocumentSession<'a, Sink>;
    fn fact(&self, _source: ByteSlice<'_>, property: SyntaxProperty) -> SyntaxValue {
        if property == SyntaxProperty::ExpressionKey {
            return SyntaxValue::Text(String::from("document"));
        }
        if property == SyntaxProperty::NumericValue {
            return SyntaxValue::Number(19_i64.into());
        }
        SyntaxValue::Absent
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            node_kinds: 20_usize.into(),
            ..WalkVocabulary::default()
        }
    }
}
impl<'a, Sink> From<(&'a DocumentGrammar, &'a mut Sink)> for DocumentSession<'a, Sink> {
    fn from((grammar, sink): (&'a DocumentGrammar, &'a mut Sink)) -> Self {
        Self(grammar, sink)
    }
}
impl<Sink: SyntaxVisitServicePort> SyntaxSessionServicePort for DocumentSession<'_, Sink> {
    fn visit(
        &mut self,
        source: ByteSlice<'_>,
        _demand: TokenDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let end =
            u32::try_from(<&[u8]>::from(source).len()).map_err(|_error| WalkError::Library)?;
        self.1.enter(SyntaxNode {
            id: 0,
            kind: self.0.0,
            tag: 0,
            ordinal: 0,
            significant: 0,
            field: 0,
            start: 0,
        });
        self.1.leave(end);
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[derive(Default)]
struct Documents(Vec<u32>);
impl SyntaxVisitServicePort for Documents {
    fn token_demand(&self, _kind: KindBits) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn enter(&mut self, node: SyntaxNode) {
        assert_eq!(
            (node.id, node.kind, node.field, node.ordinal, node.start),
            (0, 19, 0, 0, 0)
        );
    }
    fn leave(&mut self, end: u32) {
        self.0.push(end);
    }
}

#[test]
fn bound_worker_preserves_the_borrow_and_restarts_offsets() {
    let mut captured = Documents::default();
    let grammar = DocumentGrammar(19);
    let source = b"abc".as_slice().into();
    assert_eq!(
        grammar.fact(source, SyntaxProperty::ExpressionKey),
        SyntaxValue::Text(String::from("document"))
    );

    {
        assert_eq!(usize::from(grammar.grammar().node_kinds), 20);
        let mut session =
            <DocumentGrammar as SyntaxStreamServicePort>::Session::from((&grammar, &mut captured));
        for text in ["", "λ", "abc"] {
            assert_eq!(
                session.visit(text.as_bytes().into(), TokenDemand::NodesOnly),
                Ok(SyntaxAcceptance::Accepted)
            );
        }
    }
    assert_eq!(captured.0, [0, 2, 3]);
}
