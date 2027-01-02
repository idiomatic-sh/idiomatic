//! Shared test consumers and helpers for provider outbound contract and use-case tests.

use super::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
#[cfg(test)]
use super::schema::TokenSignificance;
use super::schema::{
    DiagnosticSpanList, NodeFacts, NodeInterest, NodeList, SyntaxTokenList, TokenSelection,
    WalkDecision,
};
#[cfg(test)]
use super::schema_test::{
    self, FakeFactPolicy, FakeFlowPolicy, FakeRejection, FakeSecondChild, FakeSyntaxTreeSpec,
};
#[cfg(test)]
use crate::FieldCode;
use crate::author::types::ByteSlice;
#[cfg(test)]
use crate::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
#[cfg(test)]
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use crate::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use crate::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
#[cfg(test)]
use crate::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use crate::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
#[cfg(test)]
use crate::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use crate::{ByteSpan, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};

/// No-op lexical walk for test consumers that only exercise `SyntaxTreeServicePort`.
#[derive(Clone, Copy, Debug)]
pub struct NoopLexicalWalk;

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

/// Consumer capturing root kind, child count, token count, comment count, and refusal checks.
#[derive(Clone, Copy, Debug)]
pub struct ProbeConsumer {
    /// Property queried to assert `Err(WalkError::Unsupported)`.
    pub unsupported_property: SyntaxProperty,
    /// Whether to collect tokens from direct children of root in addition to root itself.
    pub collect_child_tokens: bool,
    /// Observed root node kind bits.
    pub root_kind: u16,
    /// Observed direct children of root.
    pub child_count: usize,
    /// Observed tokens collected under `TokenSelection::All`.
    pub token_count: usize,
    /// Observed file comments.
    pub comment_count: usize,
    /// Whether querying `unsupported_property` returned `Err(WalkError::Unsupported)`.
    pub unsupported_refused: bool,
    /// Whether querying `flow_region(root)` returned `Err(WalkError::Unsupported)`.
    pub flow_refused: bool,
}

impl ProbeConsumer {
    /// Construct a fresh probe consumer checking `unsupported_property`.
    #[must_use = "discarding the probe consumer drops the outbound contract test state"]
    pub const fn new(unsupported_property: SyntaxProperty, collect_child_tokens: bool) -> Self {
        Self {
            unsupported_property,
            collect_child_tokens,
            root_kind: 0_u16,
            child_count: 0_usize,
            token_count: 0_usize,
            comment_count: 0_usize,
            unsupported_refused: false,
            flow_refused: false,
        }
    }
}

/// Bound walk session for [`ProbeConsumer`].
#[derive(Debug)]
pub struct ProbeWalk<'a, T>(&'a mut ProbeConsumer, &'a T);

impl<'a, T> From<(&'a mut ProbeConsumer, &'a T)> for ProbeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ProbeConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ProbeConsumer {
    type Scopes = NoopLexicalScopeService;

    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }

    type FlatTreeValidator = ReferenceFlatTreeValidator;

    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        ReferenceFlatTreeValidator
    }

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

/// Visitor proving `NodeInterest::AncestorsOnly` routes to `enter_ancestor` with balanced `leave`s.
struct AncestorOnlyVisitor {
    /// Count of `enter_ancestor` invocations.
    entered: usize,
    /// Count of `leave` invocations.
    left: usize,
}

impl<N: Copy + Eq> PreorderVisitorServicePort<N> for AncestorOnlyVisitor {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::AncestorsOnly
    }

    fn structural_interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::AncestorsOnly
    }

    fn enter(&mut self, _node: N, _facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let called_enter = true;
        assert!(
            !called_enter,
            "NodeInterest::AncestorsOnly must invoke enter_ancestor, never enter"
        );
        Ok(WalkDecision::SkipSubtree)
    }

    fn enter_ancestor(&mut self, _node: N, _kind: KindBits) -> Result<WalkDecision, WalkError> {
        self.entered = self.entered.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: N) {
        self.left = self.left.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, _node: N, _facts: NodeFacts) -> Result<(), WalkError> {
        let called_visit_leaf = true;
        assert!(
            !called_visit_leaf,
            "NodeInterest::AncestorsOnly must never invoke visit_leaf"
        );
        Ok(())
    }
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
        if self.0.collect_child_tokens {
            for &child in &children.0 {
                self.1.tokens(child, TokenSelection::All, &mut tokens);
            }
        }
        self.0.token_count = tokens.0.len();
        self.0.comment_count = self.1.comments().len();
        self.0.unsupported_refused =
            self.1.fact(root, self.0.unsupported_property) == Err(WalkError::Unsupported);
        self.0.flow_refused = matches!(self.1.flow_region(root), Err(WalkError::Unsupported));

        let mut diags = DiagnosticSpanList(Vec::new());
        self.1.semantic_diagnostics(&mut diags);

        let mut ancestor_probe = AncestorOnlyVisitor {
            entered: 0_usize,
            left: 0_usize,
        };
        T::Preorder::from((self.1, &mut ancestor_probe)).run()?;
        assert!(
            ancestor_probe.entered > 0_usize,
            "AncestorsOnly walk must invoke enter_ancestor on non-leaf root"
        );
        assert_eq!(
            ancestor_probe.entered, ancestor_probe.left,
            "AncestorsOnly walk must pair every enter_ancestor with a leave"
        );
        Ok(())
    }
}

/// Consumer counting the root node's direct child productions.
#[derive(Clone, Copy, Debug, Default)]
pub struct CountConsumer {
    /// Observed direct child count of root.
    pub children: usize,
}

/// Bound walk session for [`CountConsumer`].
#[derive(Debug)]
pub struct CountWalk<'a, T>(&'a mut CountConsumer, &'a T);

impl<'a, T> From<(&'a mut CountConsumer, &'a T)> for CountWalk<'a, T> {
    fn from((consumer, tree): (&'a mut CountConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for CountConsumer {
    type Scopes = NoopLexicalScopeService;

    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }

    type FlatTreeValidator = ReferenceFlatTreeValidator;

    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        ReferenceFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CountWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CountWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut out = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut out);
        self.0.children = out.0.len();
        Ok(())
    }
}

/// Open one file through `provider` and return `(acceptance, root_child_count)`.
///
/// # Errors
/// Propagates `WalkError` from `SyntaxTreeSessionServicePort::open_tree`.
pub fn open_and_count_children<P>(
    provider: &P,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<(SyntaxAcceptance, usize), WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut consumer = CountConsumer::default();
    let status = {
        let mut session = P::Session::from((
            provider,
            TreeSessionContext {
                consumer: &mut consumer,
                storage: &mut storage,
            },
        ));
        SyntaxTreeSessionServicePort::open_tree(&mut session, file, source)?
    };
    Ok((status, consumer.children))
}

#[cfg(test)]
#[test]
fn probe_and_count_consumers_observe_fake_syntax_tree() {
    let spec = FakeSyntaxTreeSpec {
        root_kind: KindBits(0),
        child_kind: KindBits(1),
        second_child_kind: FakeSecondChild::None,
        child_field: FieldCode::NO_FIELD,
        token_kind: KindBits(2),
        token_significance: TokenSignificance::Trivia,
        fact_policy: FakeFactPolicy::RefuseProperty(SyntaxProperty::DecorationItem),
        flow_policy: FakeFlowPolicy::Unsupported,
        reject_nul_file: true,
        rejection: FakeRejection::AcceptanceRejected,
    };
    let mut probe = ProbeConsumer::new(SyntaxProperty::DecorationItem, true);
    let status = schema_test::open_fake_tree(
        &mut probe,
        NameText::from("sample.txt"),
        ByteSlice::from(b"ok".as_slice()),
        spec,
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(probe.root_kind, 0_u16);
    assert_eq!(probe.child_count, 1_usize);
    assert_eq!(probe.token_count, 2_usize);
    assert_eq!(probe.comment_count, 1_usize);
    assert!(probe.unsupported_refused);
    assert!(probe.flow_refused);

    let mut counter = CountConsumer::default();
    let count_status = schema_test::open_fake_tree(
        &mut counter,
        NameText::from("sample.txt"),
        ByteSlice::from(b"ok".as_slice()),
        spec,
    );
    assert_eq!(count_status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(counter.children, 1_usize);
    assert_eq!(
        open_and_count_children(
            &DummyProvider,
            NameText::from("sample.txt"),
            ByteSlice::from(b"ok".as_slice()),
        ),
        Ok((SyntaxAcceptance::Accepted, 0_usize)),
    );
}

#[cfg(test)]
struct DummyProvider;

#[cfg(test)]
struct DummySession<'a, C>(&'a mut C);

#[cfg(test)]
impl<'a, C: TreeConsumerServicePort + 'a> From<(&'a DummyProvider, TreeSessionContext<'a, C, ()>)>
    for DummySession<'a, C>
{
    fn from((_provider, ctx): (&'a DummyProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

#[cfg(test)]
impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for DummySession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.finish_unreported();
        let (_file, _source): (NameText<'_>, ByteSlice<'_>) = (file, source);
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[cfg(test)]
impl SyntaxTreeProviderServicePort for DummyProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = DummySession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        EMPTY_WALK_VOCABULARY
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::None,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("test")
    }
}
