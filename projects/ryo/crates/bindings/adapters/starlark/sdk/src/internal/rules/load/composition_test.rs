//! Composition wiring tests proving `rules load` forwards caller-selected bindings.

use crate::cases::{Case, CaseName, Expect, Word};
use crate::public::rules::client::Client as _;
use crate::public::rules::errors::Error;
use crate::public::rules::types::{Entry, ModulePath, Request, Source};
use instrumentation::Off;
use ryo::query::select::{Query, Selector};
use ryo::query::{Rule, RuleId};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort;
use ryo_bindings::binding::types::{LoadedRules, Request as CoreRequest};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct SyntheticKind(&'static str);

struct StubBinding {
    kind: SyntheticKind,
}

impl BindingServicePort for StubBinding {
    fn load(&self, request: CoreRequest) -> Result<LoadedRules, BindingError> {
        if request.entries.is_empty() {
            return Err(BindingError::EmptyEntries);
        }
        Ok(LoadedRules(vec![Rule {
            id: request.entries[0].id.clone(),
            query: Query::of(Selector::ast(self.kind.0)),
        }]))
    }
}

struct CompositionFixture {
    binding: StubBinding,
    instruments: Off,
}

type Input = CompositionFixture;
type Value = Vec<Rule>;
type Failure = Error;

fn expected_rules(kind: SyntheticKind) -> Vec<Rule> {
    vec![Rule {
        id: RuleId::from("demo/r0"),
        query: Query::of(Selector::ast(kind.0)),
    }]
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("baseline_binding"),
        word: Word::Succeeds,
        input: || CompositionFixture {
            binding: StubBinding {
                kind: SyntheticKind("ident"),
            },
            instruments: Off,
        },
        expect: Expect::Value(|| expected_rules(SyntheticKind("ident"))),
    },
    Case {
        name: CaseName("replacement_binding"),
        word: Word::Succeeds,
        input: || CompositionFixture {
            binding: StubBinding {
                kind: SyntheticKind("call"),
            },
            instruments: Off,
        },
        expect: Expect::Value(|| expected_rules(SyntheticKind("call"))),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let client = super::composition::build(input.binding, input.instruments);
    client.load(Request {
        entries: vec![Entry {
            id: RuleId::from("demo/r0"),
            path: ModulePath::from("r0.star"),
            source: Source::from("QUERY = query(select.ast('ident'))\n"),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    })
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
