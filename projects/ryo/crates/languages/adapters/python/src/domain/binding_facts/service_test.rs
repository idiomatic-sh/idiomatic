//! Unit tests for the `binding_facts` service.

use super::constants::{BIND, READ, UNIQUE_DECLARATION};
use super::interface::BindingFactsServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::lookup_path::constants::VALUE;
use crate::domain::lookup_path::interface::LookupPathServicePort as _;
use crate::domain::model_flow::types::{FlowContext, FlowEventKind};
use crate::domain::model_reaching::types::FlowReadState;

/// Input query for fixed binding vocabulary words.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// Word for an event kind.
    Event(FlowEventKind),
    /// Word for a read context.
    Context(FlowContext),
    /// Word for a read reachability state.
    State(FlowReadState),
}

type Input = Ask;
type Value = &'static str;
type Failure = ();

/// Case rows checking canonical binding fact words.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("event_word_maps_bind"),
        word: Word::Succeeds,
        input: || Ask::Event(FlowEventKind::Bind),
        expect: Expect::Value(BIND),
    },
    Case {
        name: CaseName("event_word_maps_read"),
        word: Word::Succeeds,
        input: || Ask::Event(FlowEventKind::Read),
        expect: Expect::Value(READ),
    },
    Case {
        name: CaseName("context_word_maps_value"),
        word: Word::Succeeds,
        input: || Ask::Context(FlowContext::Value),
        expect: Expect::Value(VALUE),
    },
    Case {
        name: CaseName("state_word_maps_unique"),
        word: Word::Succeeds,
        input: || Ask::State(FlowReadState::Unique),
        expect: Expect::Value(UNIQUE_DECLARATION),
    },
];

/// Looks up the canonical fixed word for each binding classification.
fn subject(ask: Input) -> &'static str {
    let (bindings, _) = crate::factory::semantic_rows(
        crate::domain::node::service::NodeService,
        crate::factory::lexical_facts(
            crate::domain::node::service::NodeService,
            crate::fixtures::contract::QuietKit,
        ),
        crate::domain::model_names::service::ModelNamesService,
        crate::fixtures::contract::QuietKit,
    );

    let text = match ask {
        Ask::Event(kind) => bindings.event_word(kind),
        Ask::Context(context) => crate::fixtures::contracts::lookup().context_word(context),
        Ask::State(state) => bindings.state_word(state),
    };
    <&str>::from(text)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
