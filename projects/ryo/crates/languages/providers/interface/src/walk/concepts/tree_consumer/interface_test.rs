//! Test-only flat-tree validator wrappers and rejecting consumer for `TreeConsumerServicePort` tests.

use super::interface::{TreeConsumerServicePort, TreeWalkServicePort};
use crate::ByteSpan;
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use crate::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use crate::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use ryo_parser::flat_tree_validator::interface_test::{
    ReferenceFlatTreeValidator, RejectingFlatTreeValidator,
};
use ryo_parser::tree::errors::InvariantError;
use ryo_parser::tree::types::{FlatTree, ParserSource, SourceSpan};

/// Test-only [`FlatTreeValidatorServicePort`] delegating to `ReferenceFlatTreeValidator`
/// so provider test consumers run full flat-tree and comment-span validation without depending
/// directly on `ryo_parser`.
#[derive(Clone, Copy, Debug, Default)]
pub struct TestFlatTreeValidator;

impl FlatTreeValidatorServicePort for TestFlatTreeValidator {
    fn validate_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy,
    {
        ReferenceFlatTreeValidator.validate_flat_tree(tree, source)
    }

    fn validate_monotonic_spans(
        &self,
        source: ParserSource<'_>,
        spans: impl IntoIterator<Item = SourceSpan>,
    ) -> Result<(), InvariantError> {
        ReferenceFlatTreeValidator.validate_monotonic_spans(source, spans)
    }
}

/// Test-only [`TreeConsumerServicePort`] injecting a [`RejectingFlatTreeValidator`] and counting walk invocations.
#[derive(Debug)]
pub struct RejectingValidatorConsumer {
    /// Rejection mode returned by `flat_tree_validator`.
    pub mode: RejectingFlatTreeValidator,
    /// Number of times `Walk::run` was invoked (must stay `0` when validation rejects).
    pub walk_calls: usize,
}

/// Walk handle counting invocations for [`RejectingValidatorConsumer`].
#[derive(Debug)]
pub struct RejectingValidatorWalk<'a, T>(&'a mut RejectingValidatorConsumer, &'a T);

impl<'a, T> From<(&'a mut RejectingValidatorConsumer, &'a T)> for RejectingValidatorWalk<'a, T> {
    fn from((consumer, tree): (&'a mut RejectingValidatorConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for RejectingValidatorWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let _tree = self.1;
        self.0.walk_calls = self.0.walk_calls.saturating_add(1_usize);
        Ok(())
    }
}

impl TreeConsumerServicePort for RejectingValidatorConsumer {
    type Scopes = NoopLexicalScopeService;
    type FlatTreeValidator = RejectingFlatTreeValidator;
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RejectingValidatorWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;

    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}

    fn finish_unreported(&mut self) {}

    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }

    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        self.mode
    }
}

#[test]
fn test_flat_tree_validator_delegates_to_reference_contract() {
    ryo_parser::flat_tree_validator::interface_test::verify_flat_tree_validator_contract(
        &TestFlatTreeValidator,
    );
}
