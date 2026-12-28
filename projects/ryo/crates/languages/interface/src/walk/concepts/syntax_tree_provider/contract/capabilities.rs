//! Exhaustive capability self-consistency checks and bounded-stack deep-nesting probe for
//! `SyntaxTreeProviderServicePort` implementations.

use super::visitors::{NoopLexicalWalk, checked_span};
use super::{ProviderContractSpec, build_repeated};
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::SyntaxValue;
use crate::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, PreorderVisitorServicePort, PreorderWalkServicePort as _,
    SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FileSemanticSummary, NodeFacts, NodeInterest,
    ScopedDirective, WalkDecision,
};
use crate::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, DirectiveSupport, ProviderCapabilities, SyntaxTreeProviderServicePort,
    SyntaxTreeSessionServicePort as _,
};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use crate::{ByteSpan, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_relations::description::types::PropertySupport;

/// Dedicated 2 MiB thread stack budget enforcing iterative `O(1)`-stack parsing and traversal.
const DEEP_NESTING_STACK_BYTES: usize = 2_usize * 1024_usize * 1024_usize;

/// Consumer verifying exhaustive capability self-consistency on every visited AST node.
struct CapabilityCheckConsumer<'a> {
    /// Provider identity string for diagnostic assertion messages.
    identity: &'a str,
    /// Declared capability contract of the provider under test.
    capabilities: ProviderCapabilities,
    /// File byte length for validating directive and node spans.
    source_len: u32,
    /// Total AST nodes inspected across the file.
    visited_nodes: usize,
}

/// Bound tree walk session for [`CapabilityCheckConsumer`].
struct CapabilityCheckWalk<'a, 'id, T>(&'a mut CapabilityCheckConsumer<'id>, &'a T);

impl<'a, 'id, T> From<(&'a mut CapabilityCheckConsumer<'id>, &'a T)>
    for CapabilityCheckWalk<'a, 'id, T>
{
    fn from((consumer, tree): (&'a mut CapabilityCheckConsumer<'id>, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl<'id> TreeConsumerServicePort for CapabilityCheckConsumer<'id> {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "syntax diagnostic span inverted");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CapabilityCheckWalk<'a, 'id, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

/// Preorder visitor checking every catalog `SyntaxProperty` against `ProviderCapabilities`.
struct CapabilityVisitor<'a, 'id, T> {
    /// Borrowed syntax tree under inspection.
    tree: &'a T,
    /// Consumer state carrying capabilities and source length.
    out: &'a mut CapabilityCheckConsumer<'id>,
    /// Reusable byte buffer for verifying `with_fact_bytes(ExpressionKey)`.
    expr_buf: Vec<u8>,
}

impl<T: SyntaxTreeServicePort> CapabilityVisitor<'_, '_, T> {
    /// Verify `fact` and `with_fact_bytes(ExpressionKey)` self-consistency on one visited node.
    fn verify_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let (start, end) = checked_span(facts.span, self.out.source_len, "capability-node");
        self.out.visited_nodes = self.out.visited_nodes.saturating_add(1_usize);
        let supported = self.out.capabilities.supported_properties;
        for prop in SyntaxProperty::ALL {
            let outcome = self.tree.fact(node, prop);
            match supported.support(prop) {
                PropertySupport::Supported => {
                    assert!(
                        outcome.is_ok(),
                        "provider {} advertised {prop:?} as Supported but fact() returned {outcome:?} at {start}..{end}",
                        self.out.identity
                    );
                }
                PropertySupport::Unsupported => {
                    assert_eq!(
                        outcome,
                        Err(WalkError::Unsupported),
                        "provider {} marked {prop:?} as Unsupported but fact() returned {outcome:?} at {start}..{end}",
                        self.out.identity
                    );
                }
            }
        }
        if supported.support(SyntaxProperty::ExpressionKey) == PropertySupport::Supported {
            self.verify_expression_key_bytes(node, start, end)?;
        }
        Ok(())
    }

    /// Verify `with_fact_bytes(ExpressionKey)` agrees byte-for-byte with `fact(ExpressionKey)`.
    fn verify_expression_key_bytes(
        &mut self,
        node: T::Node,
        start: u32,
        end: u32,
    ) -> Result<(), WalkError> {
        self.expr_buf.clear();
        self.expr_buf.shrink_to(256_usize);
        let expr_buf = &mut self.expr_buf;
        let found = self
            .tree
            .with_fact_bytes(node, SyntaxProperty::ExpressionKey, |bytes| {
                expr_buf.extend_from_slice(bytes);
            })?;
        let direct = self.tree.fact(node, SyntaxProperty::ExpressionKey)?;
        match (found, direct) {
            (FactBytesMatch::Found(()), SyntaxValue::Expression(expr)) => {
                assert_eq!(
                    self.expr_buf.as_slice(),
                    expr.shape.as_bytes(),
                    "provider {} with_fact_bytes(ExpressionKey) disagreed with fact(ExpressionKey).shape at {start}..{end}",
                    self.out.identity
                );
            }
            (FactBytesMatch::Found(()), SyntaxValue::Text(text)) => {
                assert_eq!(
                    self.expr_buf.as_slice(),
                    text.as_bytes(),
                    "provider {} with_fact_bytes(ExpressionKey) disagreed with fact(ExpressionKey) text at {start}..{end}",
                    self.out.identity
                );
            }
            (FactBytesMatch::Absent, SyntaxValue::Absent) => {}
            (found_state, other) => {
                assert!(
                    matches!(found_state, FactBytesMatch::Absent)
                        && matches!(other, SyntaxValue::Absent),
                    "provider {} with_fact_bytes(ExpressionKey) returned {found_state:?} while fact(ExpressionKey) returned {other:?} at {start}..{end}",
                    self.out.identity
                );
            }
        }
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node>
    for CapabilityVisitor<'_, '_, T>
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.verify_node(node, facts)?;
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(&mut self, _: T::Node, _: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.verify_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CapabilityCheckWalk<'_, '_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = CapabilityVisitor {
            tree: self.1,
            out: self.0,
            expr_buf: Vec::new(),
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;

        if self.0.capabilities.binding_root_axis == BindingRootSupport::Supported {
            let mut bindings = Vec::new();
            self.1
                .binding_nodes(BindingNodeFilter::AllBindings, &mut bindings);
            let summary = self.1.semantic_summary();
            assert!(
                matches!(summary, FileSemanticSummary::Supported(_)),
                "provider {} advertises binding_root_axis=Supported but semantic_summary() returned {summary:?}",
                self.0.identity
            );
        }

        if self.0.capabilities.scoped_directives == DirectiveSupport::ScopedAttributes {
            let mut directives: Vec<ScopedDirective> = Vec::new();
            self.1.scoped_directives(&mut directives);
            for directive in &directives {
                let _span = checked_span(directive.scope, self.0.source_len, "scoped_directive");
            }
        }

        Ok(())
    }
}

/// Run exhaustive capability self-consistency checks across a small representative sample.
pub(super) fn check_capability_consistency<P>(
    provider: &P,
    identity: &str,
    spec: ProviderContractSpec<'_>,
    storage: &mut P::Storage,
) where
    P: SyntaxTreeProviderServicePort,
{
    let sample = build_repeated(spec, 2_usize);
    let source_len = u32::try_from(sample.len()).unwrap_or(u32::MAX);
    let mut consumer = CapabilityCheckConsumer {
        identity,
        capabilities: provider.capabilities(),
        source_len,
        visited_nodes: 0_usize,
    };
    let status = P::Session::from((provider, &mut consumer, storage)).open_tree(
        NameText::from(spec.file),
        ByteSlice::from(sample.as_bytes()),
    );
    assert_eq!(
        status,
        Ok(SyntaxAcceptance::Accepted),
        "provider {identity} failed to open capability consistency sample"
    );
    assert!(
        consumer.visited_nodes >= 1_usize,
        "provider {identity} capability consistency sample visited zero nodes"
    );
}

/// Minimal full-preorder consumer used inside [`check_deep_nesting_probe`].
struct DeepNestingConsumer {
    /// File byte length for span validation.
    source_len: u32,
    /// Total AST nodes visited in preorder.
    nodes: usize,
    /// Total `enter` / `enter_ancestor` callbacks observed.
    enters: usize,
    /// Total `leave` callbacks observed.
    leaves: usize,
}

/// Bound walk session for [`DeepNestingConsumer`].
struct DeepNestingWalk<'a, T>(&'a mut DeepNestingConsumer, &'a T);

impl<'a, T> From<(&'a mut DeepNestingConsumer, &'a T)> for DeepNestingWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DeepNestingConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DeepNestingConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        assert!(span.end >= span.start, "syntax diagnostic span inverted");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DeepNestingWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

/// Preorder visitor enforcing balanced traversal and in-bounds spans under bounded stack.
struct DeepNestingVisitor<'a>(&'a mut DeepNestingConsumer);

impl<Node> PreorderVisitorServicePort<Node> for DeepNestingVisitor<'_>
where
    Node: Copy + Eq,
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, _: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let _span = checked_span(facts.span, self.0.source_len, "deep-nesting-node");
        self.0.nodes = self.0.nodes.saturating_add(1_usize);
        self.0.enters = self.0.enters.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(&mut self, _: Node, _: KindBits) -> Result<WalkDecision, WalkError> {
        self.0.nodes = self.0.nodes.saturating_add(1_usize);
        self.0.enters = self.0.enters.saturating_add(1_usize);
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: Node) {
        self.0.leaves = self.0.leaves.saturating_add(1_usize);
    }

    fn visit_leaf(&mut self, _: Node, facts: NodeFacts) -> Result<(), WalkError> {
        let _span = checked_span(facts.span, self.0.source_len, "deep-nesting-leaf");
        self.0.nodes = self.0.nodes.saturating_add(1_usize);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DeepNestingWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = DeepNestingVisitor(self.0);
        T::Preorder::from((self.1, &mut visitor)).run()?;
        assert_eq!(
            self.0.enters, self.0.leaves,
            "deep nesting traversal enter/leave mismatch: enters={} leaves={}",
            self.0.enters, self.0.leaves
        );
        Ok(())
    }
}

/// Run `open_tree` and a full preorder walk on a dedicated 2 MiB stack thread to verify
/// iterative `O(1)`-stack parsing and traversal on deeply nested (128 KiB+) inputs.
///
/// # Panics
/// Panics if spawning the 2 MiB worker thread fails, if `open_tree` returns an unexpected
/// error or undetermined status, or if traversal violates span or enter/leave balance invariants.
pub fn check_deep_nesting_probe<P>(provider: &P, file_name: NameText<'_>, source: ByteSlice<'_>)
where
    P: SyntaxTreeProviderServicePort + Sync,
{
    let source_bytes: &[u8] = source.into();
    let source_len = u32::try_from(source_bytes.len()).unwrap_or(u32::MAX);
    let join_outcome = std::thread::scope(|scope| {
        let spawned = std::thread::Builder::new()
            .name(String::from("deep-nesting-probe"))
            .stack_size(DEEP_NESTING_STACK_BYTES)
            .spawn_scoped(scope, move || {
                let mut storage = provider.storage();
                let mut consumer = DeepNestingConsumer {
                    source_len,
                    nodes: 0_usize,
                    enters: 0_usize,
                    leaves: 0_usize,
                };
                let status = P::Session::from((provider, &mut consumer, &mut storage))
                    .open_tree(file_name, source);
                let identity = provider.provider_identity();
                assert!(
                    matches!(
                        status,
                        Ok(SyntaxAcceptance::Accepted | SyntaxAcceptance::Rejected)
                    ),
                    "provider {identity} deep nesting probe returned unexpected status {status:?}"
                );
                if status == Ok(SyntaxAcceptance::Accepted) {
                    assert!(
                        consumer.nodes >= 1_usize,
                        "provider {identity} accepted deep nesting input but visited zero nodes"
                    );
                }
            });
        match spawned {
            Ok(handle) => handle.join(),
            Err(err) => {
                assert!(
                    err.to_string().is_empty() && !err.to_string().is_empty(),
                    "failed to spawn 2 MiB deep-nesting probe thread: {err}"
                );
                Ok(())
            }
        }
    });
    if let Err(payload) = join_outcome {
        std::panic::resume_unwind(payload);
    }
}
