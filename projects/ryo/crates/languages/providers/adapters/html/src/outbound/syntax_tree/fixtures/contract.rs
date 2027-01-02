//! Shared independent behavioral contract for every `SyntaxTreeOutboundPort` implementation.

use super::super::interface::SyntaxTreeOutboundPort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::SyntaxPropertyMask;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface_test::ProbeConsumer;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{NameText, SyntaxAcceptance, SyntaxProperty};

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
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(file, source)
}

/// Verify that any `SyntaxTreeOutboundPort` satisfies the shared language-fact contract.
pub(crate) fn check(adapter: &impl SyntaxTreeOutboundPort) {
    let capabilities = adapter.capabilities();
    assert_ne!(capabilities.supported_properties, SyntaxPropertyMask::EMPTY);
    let identity = adapter.provider_identity();
    assert!(!<&str>::from(identity).is_empty());
    let mut storage = adapter.storage();
    let mut consumer = ProbeConsumer::new(SyntaxProperty::DecorationItem, true);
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
