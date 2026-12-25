//! Deterministic fake implementation of `SyntaxTreeOutboundPort` for consumer unit tests.

use super::super::interface::SyntaxTreeOutboundPort;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Dialect, Kind, ScriptPath};
use crate::domain::tokens::types::Token;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FlowDemand, NodeFacts, NodeOperator, OperatorTag, SyntaxToken,
    TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{ByteSpan, FieldCode, NameText, SyntaxAcceptance, SyntaxProperty, TokenDemand};

/// Minimal two-node fake syntax tree satisfying `SyntaxTreeServicePort`.
struct FakeTree {
    /// Active lexical token demand.
    demand: TokenDemand,
    /// Single synthetic token emitted under `WithTokens`.
    tokens: [SyntaxToken; 1],
    /// Single synthetic comment.
    comments: [RawComment; 1],
    /// Empty flow graph.
    flow: FileFlow,
}

impl SyntaxTreeServicePort for FakeTree {
    type Node = u8;

    fn root(&self) -> Self::Node {
        0_u8
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let (kind, field) = match node {
            0_u8 => (Node::Program, Field::None),
            _ => (Node::VariableDeclaration, Field::Body),
        };
        NodeFacts {
            kind: syntax_types::kind_bits(Kind::Node(kind)),
            field: FieldCode::from(field),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: 0_u32.into(),
                end: 1_u32.into(),
            },
        }
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if node == 0_u8 {
            out.push(1_u8);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if node == 0_u8 && self.node(1_u8).field == field {
            out.push(1_u8);
        }
    }

    fn tokens(
        &self,
        _node: Self::Node,
        _selection: ryo_language::walk::concepts::syntax_tree::schema::TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if self.demand == TokenDemand::WithTokens {
            out.extend_from_slice(&self.tokens);
        }
    }

    fn fact(&self, _node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::DecorationItem {
            Err(WalkError::Unsupported)
        } else {
            Ok(SyntaxValue::Absent)
        }
    }

    fn comments(&self) -> &[RawComment] {
        &self.comments
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

    fn has_token_kind(&self, _kind: ryo_language::KindBits) -> ryo_language::Flag {
        ryo_language::Flag::Raised
    }

    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Ok(&self.flow)
    }
}

/// Deterministic fake `SyntaxTreeOutboundPort` double.
pub(crate) struct SyntaxTreeFake;

/// Borrowed session for `SyntaxTreeFake`.
pub(crate) struct FakeSession<'a, C>(&'a mut C);

impl SyntaxTreeOutboundPort for SyntaxTreeFake {
    type Storage = ();

    fn storage(&self) -> Self::Storage {}

    fn dialect(&self, file: NameText<'_>) -> Result<Dialect, WalkError> {
        Option::from(ScriptPath(SourcePath::from(<&str>::from(file)))).ok_or(WalkError::Unsupported)
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FakeSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a SyntaxTreeFake, &'a mut C, &'a mut ())> for FakeSession<'a, C> {
    fn from((_provider, consumer, ()): (&'a SyntaxTreeFake, &'a mut C, &'a mut ())) -> Self {
        Self(consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FakeSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let _text = str::from_utf8(source.into()).map_err(|_error| WalkError::Rejected)?;
        let span = ByteSpan {
            start: 0_u32.into(),
            end: 1_u32.into(),
        };
        let tree = FakeTree {
            demand,
            tokens: [SyntaxToken {
                kind: syntax_types::kind_bits(Kind::Token(Token::Keyword)),
                field: FieldCode::NO_FIELD,
                span,
                significance: TokenSignificance::Significant,
            }],
            comments: [RawComment { span, body: span }],
            flow: FileFlow::default(),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
