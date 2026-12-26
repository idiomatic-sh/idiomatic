# idiomatic-sh-ryo-bash

Ryo’s Bash provider reads shell scripts with `tree-sitter-bash` so queries can inspect commands, expansions, control flow, comments, and lexical variable/function bindings.

## Usage example

```rust
use ryo_bash::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FlowDemand;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
    TokenDemand,
};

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

impl TreeConsumerServicePort for CountingConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CountingWalk<'a, T>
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
    let mut session = P::Session::from((provider, consumer, &mut storage));
    session.open_tree(
        NameText::from("script.sh"),
        ByteSlice::from(b"echo hello\n".as_slice()),
        TokenDemand::NodesOnly,
        FlowDemand::Dormant,
    )
}

fn main() -> Result<(), WalkError> {
    let bash = ryo_bash::factory::new(Quiet, Settings::default());
    let mut consumer = CountingConsumer { root_kind: u16::MAX };
    let accepted = open_sample(&bash, &mut consumer)?;
    assert_eq!(accepted, SyntaxAcceptance::Accepted);
    assert_ne!(consumer.root_kind, u16::MAX);
    Ok(())
}
```
