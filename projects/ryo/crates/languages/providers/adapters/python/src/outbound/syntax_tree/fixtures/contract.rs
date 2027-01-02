//! Shared independent behavioral contract for every `SyntaxTreeOutboundPort` implementation.

use super::super::interface::SyntaxTreeOutboundPort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface_test::ProbeConsumer;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{NameText, SyntaxAcceptance, SyntaxProperty};

/// Open one Python file through `SyntaxTreeOutboundPort`.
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

/// Verify that any `SyntaxTreeOutboundPort` satisfies the shared Python language-fact contract.
pub(crate) fn check(adapter: &impl SyntaxTreeOutboundPort) {
    let _caps = adapter.capabilities();
    let identity = adapter.provider_identity();
    assert!(!identity.0.is_empty());

    let mut storage = adapter.storage();
    let mut consumer = ProbeConsumer::new(SyntaxProperty::DecorationItem, false);
    let sample = b"# hello\ndef main():\n    return 1\n";
    let expected_root = syntax_types::kind_bits(Kind::Node(Node::Module)).0;

    assert_eq!(
        open_file(
            adapter,
            &mut consumer,
            &mut storage,
            NameText::from("sample.py"),
            ByteSlice::from(sample.as_slice()),
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(consumer.root_kind, expected_root);
    assert_eq!(consumer.child_count, 1);
    assert!(consumer.token_count > 0);
    assert_eq!(consumer.comment_count, 1);
    assert!(consumer.unsupported_refused);
    assert!(consumer.flow_refused);

    assert_eq!(
        open_file(
            adapter,
            &mut consumer,
            &mut storage,
            NameText::from("bad\0.py"),
            ByteSlice::from(sample.as_slice()),
        ),
        Err(WalkError::Library)
    );
}
