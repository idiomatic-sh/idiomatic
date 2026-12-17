//! Unit tests for the `binding_facts` service.
use super::constants::{BIND, READ, UNIQUE_DECLARATION};
use super::interface::BindingFactsServicePort;
use super::interface::BindingProjectionServicePort as _;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::lookup_path::constants::VALUE;
use crate::domain::lookup_path::interface::LookupPathServicePort as _;
use crate::domain::model_flow::types::{FlowContext, FlowEventKind};
use crate::domain::model_names::types::FactWords;
use crate::domain::model_reaching::types::FlowReadState;
use crate::domain::model_view::interface::ModelViewServicePort as _;
use crate::domain::model_view::types::{FillBuffers, PythonFile};

use crate::domain::model_view::types::ModelPart;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Positions, REBIND, node};
use crate::outbound::syntax::fixtures::library as model_view;
use crate::outbound::syntax::fixtures::library::{IndexedModel, ModelFixture};
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use std::sync::Arc;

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
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let bindings = crate::factory::semantic_rows(
        Arc::new(lookups.builder()),
        lookups.names.clone(),
        crate::fixtures::contracts::nodes(),
        crate::fixtures::contracts::lexical_facts(
            crate::fixtures::contracts::spelling(),
            crate::fixtures::contracts::nodes(),
            &lookups,
        ),
        crate::fixtures::contracts::spelling(),
        &lookups,
    )
    .bindings;

    let text = match ask {
        Ask::Event(kind) => bindings.event_word(kind),
        Ask::Context(context) => crate::fixtures::contracts::lookup().context_word(context),
        Ask::State(state) => bindings.state_word(state),
    };
    <&str>::from(text)
}

/// Check the second definition, its predecessor and the read following both assignments.
fn check(service: &impl BindingFactsServicePort) {
    let mut fixture = ModelFixture::new(&ryo_provider_fixtures::trees(QuietKit));
    let parsed = model_view::module(REBIND, fixture.settings);
    let indexed = IndexedModel::new(&mut fixture, &parsed);
    let mut graph = indexed.view(&mut fixture, FileId::from(0));
    let mut storage = FillBuffers::default();
    let mut file = graph.projection(REBIND, &mut storage);
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );

    let expected_binding_event = Positions(vec![node(2), node(5), node(8)]);
    let mut binding_event = Positions::default();
    assert_ne!(binding_event, expected_binding_event);
    projection(service, &mut file, &mut binding_event).binding_event_rows(&mut words);
    assert_eq!(binding_event, expected_binding_event);

    let expected_binding_read = Positions(vec![node(8)]);
    let mut binding_read = Positions::default();
    assert_ne!(binding_read, expected_binding_read);
    projection(service, &mut file, &mut binding_read).binding_read_rows(&mut words);
    assert_eq!(binding_read, expected_binding_read);

    let expected_binding_resolution = Positions(vec![node(5)]);
    let mut binding_resolution = Positions::default();
    assert_ne!(binding_resolution, expected_binding_resolution);
    projection(service, &mut file, &mut binding_resolution).binding_resolution_rows(&mut words);
    assert_eq!(binding_resolution, expected_binding_resolution);

    let expected_binding_shadow = Positions(vec![node(5)]);
    let mut binding_shadow = Positions::default();
    assert_ne!(binding_shadow, expected_binding_shadow);
    projection(service, &mut file, &mut binding_shadow).binding_shadow_rows(&mut words);
    assert_eq!(binding_shadow, expected_binding_shadow);

    let expected_binding_use = Positions(vec![node(5)]);
    let mut binding_use = Positions::default();
    assert_ne!(binding_use, expected_binding_use);
    projection(service, &mut file, &mut binding_use).binding_use_rows(&mut words);
    assert_eq!(binding_use, expected_binding_use);

    let expected_lookup_scope = Positions(vec![node(0)]);
    let mut lookup_scope = Positions::default();
    assert_ne!(lookup_scope, expected_lookup_scope);
    projection(service, &mut file, &mut lookup_scope).lookup_scope_rows(&mut words);
    assert_eq!(lookup_scope, expected_lookup_scope);

    assert_eq!(
        service.event_word(FlowEventKind::Read),
        ryo_language::NameText::from("read")
    );
    assert_eq!(
        service.state_word(FlowReadState::Unique),
        ryo_language::NameText::from("unique-declaration")
    );
    let read = crate::fixtures::contracts::model_builder(QuietKit).read(&mut file, ModelPart::Flow);
    let mut known = FactWords::default();
    assert_eq!(
        service
            .read_row(
                read,
                &mut words,
                &mut known,
                read.model.flow.reads.first().expect("one read")
            )
            .reference,
        node(8)
    );
    assert_eq!(
        service
            .shadow_row(
                read,
                &mut words,
                &mut known,
                read.model.flow.shadows.first().expect("one shadow")
            )
            .previous,
        node(2)
    );
}

#[test]
fn succeeds() {
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let facts = crate::fixtures::contracts::lexical_facts(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::nodes(),
        &lookups,
    );
    let lookup = Arc::new(crate::domain::lookup_path::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::scopes(),
        Arc::clone(&facts),
        lookups.declarations,
        lookups.definitions,
        QuietKit,
    ));
    check(&super::factory::new(
        Arc::new(crate::fixtures::contracts::model_builder(QuietKit)),
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::scopes(),
        facts,
        lookup,
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Bind each requested sink to the fixture's in-progress model.
fn projection<'a, 'f, S, Out>(
    service: &'a S,
    file: &'a mut PythonFile<'f>,
    rows: &'a mut Out,
) -> S::Projection<'a, 'f, Out>
where
    S: BindingFactsServicePort,
{
    S::Projection::from((service, file, rows))
}
