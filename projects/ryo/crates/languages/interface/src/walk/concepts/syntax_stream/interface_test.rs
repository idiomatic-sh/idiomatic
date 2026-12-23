//! A worker borrows one output for multiple independent grammar visits.
use super::interface::SyntaxStreamServicePort;
use super::schema::SyntaxValue;
use crate::NameText;
use crate::SyntaxProperty;
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use crate::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest, FileFacts};
use crate::walk::concepts::syntax_visit::schema::{SiblingSignificance, SyntaxDemand};

use crate::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use crate::walk::concepts::syntax_visit::schema::{ChildKinds, SyntaxNode, VisitDecision};
use crate::{KindBits, SyntaxAcceptance, TokenDemand};

struct DocumentGrammar(u32);
struct DocumentSession<'a, Sink>(&'a DocumentGrammar, &'a mut Sink);

impl SyntaxStreamServicePort for DocumentGrammar {
    type Storage = ();
    type Session<'a, Sink: SyntaxVisitServicePort + 'a> = DocumentSession<'a, Sink>;
    const BINDING_BYTES: &'static [u8] = &[];

    fn expression_prefix<'a>(&self, source: ByteSlice<'a>) -> impl Iterator<Item = u8> + 'a {
        <&[u8]>::from(source).iter().copied()
    }
    fn fact(
        &self,
        _storage: &mut Self::Storage,
        file: NameText<'_>,
        _source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        if property == SyntaxProperty::StaticName {
            return SyntaxValue::Text(file.0.to_owned());
        }
        if property == SyntaxProperty::NumericValue {
            return SyntaxValue::Number(19_i64.into());
        }
        SyntaxValue::Absent
    }
    fn contextual(&self) -> &'static [SyntaxProperty] {
        &[]
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 20_usize.into(),
            ..WalkVocabulary::default()
        }
    }
}
impl<'a, Sink> From<(&'a DocumentGrammar, &'a mut Sink, &'a mut ())> for DocumentSession<'a, Sink> {
    fn from((grammar, sink, ()): (&'a DocumentGrammar, &'a mut Sink, &'a mut ())) -> Self {
        Self(grammar, sink)
    }
}
impl<Sink: SyntaxVisitServicePort> SyntaxSessionServicePort for DocumentSession<'_, Sink> {
    fn visit(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
        _demand: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let end =
            u32::try_from(<&[u8]>::from(source).len()).map_err(|_error| WalkError::Library)?;
        let kind = u16::try_from(self.0.0).expect("fixture kind").into();
        assert_eq!(self.1.wants_children(kind), SyntaxDemand::Skip);
        assert_eq!(self.1.begin_node(kind, ChildKinds(0)), VisitDecision::Enter);
        self.1.enter(SyntaxNode {
            id: 0,
            kind: self.0.0,
            tag: 0,
            ordinal: 0,
            significance: SiblingSignificance::Significant,
            significant: 0,
            field: 0,
            start: 0,
        });
        self.1.leave(end);
        assert_eq!(
            self.1.requests(&mut facts.requests)?,
            CommentDemand::Dormant
        );
        assert!(facts.requests.is_empty());
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[derive(Default)]
struct Documents(Vec<u32>);
impl SyntaxVisitServicePort for Documents {
    fn requests(&mut self, _output: &mut Vec<FactRequest>) -> Result<CommentDemand, WalkError> {
        Ok(CommentDemand::Dormant)
    }
    fn wants_children(&self, _kind: KindBits) -> SyntaxDemand {
        SyntaxDemand::Skip
    }
    fn token_kinds(&self) -> ChildKinds {
        ChildKinds(0)
    }
    fn visit_leaf(&mut self, node: SyntaxNode, end: u32) {
        if self.begin_node(
            u16::try_from(node.kind).expect("valid kind").into(),
            ChildKinds(0),
        ) == VisitDecision::Enter
        {
            self.enter(node);
        }
        self.leave(end);
    }
    fn begin_node(&mut self, _kind: KindBits, _children: ChildKinds) -> VisitDecision {
        VisitDecision::Enter
    }
    fn wants_fields(&self, _parent: KindBits) -> SyntaxDemand {
        SyntaxDemand::Resolve
    }
    fn wants_tag(&self, _kind: KindBits) -> SyntaxDemand {
        SyntaxDemand::Resolve
    }
    fn token_demand(&self, _kind: KindBits, _: u32, _: u32) -> TokenDemand {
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
        grammar.fact(
            &mut (),
            "document".into(),
            source,
            SyntaxProperty::StaticName
        ),
        SyntaxValue::Text(String::from("document"))
    );

    {
        assert_eq!(usize::from(grammar.grammar().node_kinds), 20);
        let mut storage = ();
        let mut session = <DocumentGrammar as SyntaxStreamServicePort>::Session::from((
            &grammar,
            &mut captured,
            &mut storage,
        ));
        for text in ["", "λ", "abc"] {
            assert_eq!(
                session.visit(
                    "sample".into(),
                    text.as_bytes().into(),
                    TokenDemand::NodesOnly,
                    &mut FileFacts::default()
                ),
                Ok(SyntaxAcceptance::Accepted)
            );
        }
    }
    assert_eq!(captured.0, [0, 2, 3]);
}
