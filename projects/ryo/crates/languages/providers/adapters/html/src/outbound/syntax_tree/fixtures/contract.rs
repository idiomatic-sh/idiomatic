//! Shared independent behavioral contract for every `SyntaxTreeOutboundPort` implementation.

use super::super::interface::SyntaxTreeOutboundPort;
use super::super::types::SessionState;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::SyntaxPropertyMask;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeList, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance, SyntaxProperty};

/// Consumer capturing root kind, direct child count, token count, and comment count.
#[derive(Default)]
struct ProbeConsumer {
    /// Observed root node kind bits.
    root_kind: u16,
    /// Observed direct children of root.
    child_count: usize,
    /// Observed total tokens across tree under the active demand.
    token_count: usize,
    /// Observed file comments.
    comment_count: usize,
    /// Whether querying an unsupported property returned `Err(WalkError::Unsupported)`.
    unsupported_refused: bool,
}

/// Bound walk session for `ProbeConsumer`.
struct ProbeWalk<'a, T>(&'a mut ProbeConsumer, &'a T);

impl<'a, T> From<(&'a mut ProbeConsumer, &'a T)> for ProbeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ProbeConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for ProbeConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = ProbeWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ProbeWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let facts = self.1.node(root);
        self.0.root_kind = facts.kind.0;
        let mut children = NodeList(Vec::new());
        self.1.children(root, &mut children);
        self.0.child_count = children.0.len();
        let mut tokens = SyntaxTokenList(Vec::new());
        self.1.tokens(root, TokenSelection::All, &mut tokens);
        for &child in &children.0 {
            self.1.tokens(child, TokenSelection::All, &mut tokens);
        }
        self.0.token_count = tokens.0.len();
        self.0.comment_count = self.1.comments().len();
        self.0.unsupported_refused =
            self.1.fact(root, SyntaxProperty::DecorationItem) == Err(WalkError::Unsupported);
        Ok(())
    }
}

/// Bind a session through `SyntaxTreeOutboundPort` and open one file.
fn open_file<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, SessionState { consumer, storage }));
    session.open_tree(file, source)
}

/// Verify that any `SyntaxTreeOutboundPort` satisfies the shared language-fact contract.
pub(crate) fn check(adapter: &impl SyntaxTreeOutboundPort) {
    let capabilities = adapter.capabilities();
    assert_ne!(capabilities.supported_properties, SyntaxPropertyMask::EMPTY);
    let identity = adapter.provider_identity();
    assert!(!<&str>::from(identity).is_empty());
    let mut storage = adapter.storage();
    let mut consumer = ProbeConsumer::default();
    let sample = b"<!doctype html><!-- note --><html><body><p>Hi</p></body></html>";
    let expected_root = syntax_types::kind_bits(Kind::Node(Node::Document)).0;

    assert_eq!(
        open_file(
            adapter,
            &mut consumer,
            &mut storage,
            NameText::from("index.html"),
            ByteSlice::from(sample.as_slice()),
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(consumer.root_kind, expected_root);
    assert!(consumer.child_count >= 1_usize);
    assert!(consumer.token_count > 0_usize);
    assert_eq!(consumer.comment_count, 1_usize);
    assert!(consumer.unsupported_refused);

    assert_eq!(
        open_file(
            adapter,
            &mut consumer,
            &mut storage,
            NameText::from("notes.txt"),
            ByteSlice::from(b"hello".as_slice()),
        ),
        Err(WalkError::Unsupported)
    );

    assert_eq!(
        open_file(
            adapter,
            &mut consumer,
            &mut storage,
            NameText::from("bad.html"),
            ByteSlice::from(&[0xff_u8, 0xfe_u8][..]),
        ),
        Err(WalkError::Rejected)
    );
}
