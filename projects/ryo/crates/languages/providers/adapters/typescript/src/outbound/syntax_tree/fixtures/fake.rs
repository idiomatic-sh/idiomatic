//! Deterministic fake implementation of `SyntaxTreeOutboundPort` for consumer unit tests.

use super::super::interface::SyntaxTreeOutboundPort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::syntax::types::{Dialect, DialectResolution, ScriptPath};
use crate::domain::tokens::types::Token;
use ryo_language::SyntaxProperty;
use ryo_language::SyntaxPropertyMask;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::walk::concepts::syntax_tree::schema_test::{
    self, FakeFactPolicy, FakeFlowPolicy, FakeRejection, FakeSecondChild, FakeSyntaxTreeSpec,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldCode,
    MultiValuedFields, NameText, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxAcceptance,
};

/// Deterministic fake `SyntaxTreeOutboundPort` double.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SyntaxTreeFake;

/// Borrowed session for `SyntaxTreeFake`.
pub(crate) struct FakeSession<'a, C>(&'a mut C);

impl SyntaxTreeOutboundPort for SyntaxTreeFake {
    type Storage = ();

    fn storage(&self) -> Self::Storage {}

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::MayBeSynthetic,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        }
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from("typescript:fake")
    }

    fn dialect(&self, file: NameText<'_>) -> Result<Dialect, WalkError> {
        match DialectResolution::from(ScriptPath(SourcePath::from(<&str>::from(file)))) {
            DialectResolution::Matched(dialect) => Ok(dialect),
            DialectResolution::Unknown => Err(WalkError::Unsupported),
        }
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FakeSession<'a, C>
    where
        Self: 'a;
}

impl<'a, C> From<(&'a SyntaxTreeFake, TreeSessionContext<'a, C, ()>)> for FakeSession<'a, C> {
    fn from((_provider, context): (&'a SyntaxTreeFake, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(context.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FakeSession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        schema_test::open_fake_tree(
            self.0,
            file,
            source,
            FakeSyntaxTreeSpec {
                root_kind: syntax_types::kind_bits(Kind::Node(Node::Program)),
                child_kind: syntax_types::kind_bits(Kind::Node(Node::VariableDeclaration)),
                second_child_kind: FakeSecondChild::None,
                child_field: FieldCode::NO_FIELD,
                token_kind: syntax_types::kind_bits(Kind::Token(Token::Keyword)),
                token_significance: TokenSignificance::Significant,
                fact_policy: FakeFactPolicy::RefuseProperty(SyntaxProperty::DecorationItem),
                flow_policy: FakeFlowPolicy::EmptyRegion,
                reject_nul_file: false,
                rejection: FakeRejection::WalkErrorRejected,
            },
        )
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
