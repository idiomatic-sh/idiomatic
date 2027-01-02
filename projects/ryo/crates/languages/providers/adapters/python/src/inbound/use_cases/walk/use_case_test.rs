//! Unit tests for the Python `walk` use case (`SyntaxTreeProviderServicePort`).

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::fixtures::fake::SyntaxTreeFake;
use crate::settings::{Settings, TargetVersion};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::NodeList;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Consumer capturing the direct-child count observed through the walk provider.
#[derive(Default)]
struct CountConsumer {
    /// Observed number of direct children under root.
    children: usize,
}

/// Bound walk session for `CountConsumer`.
struct CountWalk<'a, T>(&'a mut CountConsumer, &'a T);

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
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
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
        let mut kids = NodeList(Vec::new());
        self.1.children(self.1.root(), &mut kids);
        self.0.children = kids.0.len();
        Ok(())
    }
}

/// What a row exercises on the `walk` use case.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Open a valid Python file through the provider session.
    OpenValid,
    /// Query the published grammar vocabulary.
    Vocabulary,
    /// Verify `provider_identity` distinguishes Python target versions.
    Identity,
}

type Input = Given;
type Value = usize;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("opens_tree_and_forwards_children_from_adapter"),
        word: Word::Succeeds,
        input: || Given::OpenValid,
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("vocabulary_publishes_python_module_root"),
        word: Word::Succeeds,
        input: || Given::Vocabulary,
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("python_provider_identity_distinguishes_target_versions"),
        word: Word::Succeeds,
        input: || Given::Identity,
        expect: Expect::Value(1),
    },
];

/// Opens one file through any `SyntaxTreeProviderServicePort`.
fn open_provider<P, C>(
    provider: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((provider, TreeSessionContext { consumer, storage }));
    session.open_tree(
        NameText::from("sample.py"),
        ByteSlice::from(b"def f():\n    pass\n".as_slice()),
    )
}

/// Runs one case row against `super::factory::new` backed by `SyntaxTreeFake`.
fn subject(given: Input) -> Result<Value, Failure> {
    let labels = crate::domain::labels::factory::new(QuietKit);
    let syntax = crate::domain::syntax::factory::new(QuietKit, labels);
    let provider = super::factory::new(syntax, SyntaxTreeFake);
    match given {
        Given::OpenValid => {
            let mut storage = provider.storage();
            let mut consumer = CountConsumer::default();
            let accepted = open_provider(&provider, &mut consumer, &mut storage)?;
            assert_eq!(accepted, SyntaxAcceptance::Accepted);
            Ok(consumer.children)
        }
        Given::Vocabulary => Ok(provider.grammar().roots.len()),
        Given::Identity => {
            let py38_a = crate::factory::new(QuietKit, Settings::new(TargetVersion::Py38));
            let py38_b = crate::factory::new(QuietKit, Settings::new(TargetVersion::Py38));
            let py312 = crate::factory::new(QuietKit, Settings::new(TargetVersion::Py312));
            let latest = crate::factory::new(QuietKit, Settings::latest());

            let id_38_a = py38_a.provider_identity();
            let id_38_b = py38_b.provider_identity();
            let id_312 = py312.provider_identity();
            let id_latest = latest.provider_identity();

            assert!(
                !id_38_a.as_ref().is_empty(),
                "provider_identity must be non-empty"
            );
            assert_eq!(
                id_38_a, id_38_b,
                "identical Python settings must produce identical provider_identity"
            );
            assert_ne!(
                id_38_a, id_312,
                "distinct Python target versions must produce distinct provider_identity"
            );
            assert_ne!(
                id_312, id_latest,
                "explicit Py312 and Latest must produce distinct provider_identity"
            );
            Ok(1)
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
