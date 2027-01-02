# idiomatic-sh-ryo-python

Ryo’s Python provider reads source files and type stubs so queries can trace names to definitions and inspect imports and calls.

## Usage example

```rust
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
};
use ryo_python::settings::Settings;

#[derive(Clone, Copy)]
struct Quiet;

impl Instruments for Quiet {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, _: (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct CountingConsumer {
    root_kind: u16,
}

struct CountingWalk<'a, T>(&'a mut CountingConsumer, &'a T);

impl<'a, T> From<(&'a mut CountingConsumer, &'a T)> for CountingWalk<'a, T> {
    fn from((consumer, tree): (&'a mut CountingConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct NoopLexicalWalk;

impl<'a, L> From<(&'a mut CountingConsumer, &'a L)> for NoopLexicalWalk {
    fn from((_consumer, _lexical): (&'a mut CountingConsumer, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for CountingConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CountingWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CountingWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.root_kind = self.1.node(self.1.root()).kind.0;
        Ok(())
    }
}

fn open_sample<P: SyntaxTreeProviderServicePort>(
    provider: &P,
    consumer: &mut CountingConsumer,
) -> Result<SyntaxAcceptance, WalkError> {
    let mut storage = provider.storage();
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer,
            storage: &mut storage,
        },
    ));
    session.open_tree(
        NameText::from("api/client.py"),
        ByteSlice::from(b"def ping() -> int:\n    return 1\n".as_slice()),
    )
}

fn main() -> Result<(), WalkError> {
    let python = ryo_python::factory::new(Quiet, Settings::latest());
    let mut consumer = CountingConsumer { root_kind: u16::MAX };
    let accepted = open_sample(&python, &mut consumer)?;
    assert_eq!(accepted, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.root_kind, 0);
    Ok(())
}
```
