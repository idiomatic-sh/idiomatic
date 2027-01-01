//! Behavioral unit tests for `rules::Client` covering single-file, params, and all error variants.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::public::rules::client::Client as _;
use crate::public::rules::errors::Error;
use crate::public::rules::types::{
    Entry, ErrorDetail, ModulePath, ParamKey, ParamValue, Request, Source,
};
use instrumentation::Off;
use ryo::query::select::{NodeVar, Query, Selector};
use ryo::query::{Rule, RuleId};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort;
use ryo_bindings::binding::types::{
    ErrorDetail as CoreErrorDetail, LoadedRules, Request as CoreRequest,
};
use std::collections::BTreeMap;

struct FailingBinding(BindingError);

impl BindingServicePort for FailingBinding {
    fn load(&self, _: CoreRequest) -> Result<LoadedRules, BindingError> {
        Err(self.0.clone())
    }
}

enum EntryMode {
    Live,
    Failing(BindingError),
}

struct EntryInput {
    mode: EntryMode,
    request: Request,
}

type Input = EntryInput;
type Value = Vec<Rule>;
type Failure = Error;

fn valid_single_request() -> Request {
    Request {
        entries: vec![Entry {
            id: RuleId::from("demo/r0"),
            path: ModulePath::from("r0.star"),
            source: Source::from("QUERY = query(select.ast('ident', text = params['target']))\n"),
            params: BTreeMap::from([(ParamKey::from("target"), ParamValue::from("eval"))]),
        }],
        libraries: BTreeMap::new(),
    }
}

fn valid_single_expected() -> Vec<Rule> {
    vec![Rule {
        id: RuleId::from("demo/r0"),
        query: Query::of(
            Selector::ast("ident")
                .bind(NodeVar::scoped(0_usize.into(), 1_usize.into()))
                .text("eval"),
        ),
    }]
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("loads_single_rule_with_param"),
        word: Word::Succeeds,
        input: || EntryInput {
            mode: EntryMode::Live,
            request: valid_single_request(),
        },
        expect: Expect::Value(valid_single_expected),
    },
    Case {
        name: CaseName("refuses_empty_entries"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Live,
            request: Request {
                entries: Vec::new(),
                libraries: BTreeMap::new(),
            },
        },
        expect: Expect::Error(|| Error::EmptyEntries),
    },
    Case {
        name: CaseName("refuses_blank_rule_id"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::BlankRuleId),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| Error::BlankRuleId),
    },
    Case {
        name: CaseName("refuses_duplicate_rule_id"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::DuplicateRuleId),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| Error::DuplicateRuleId),
    },
    Case {
        name: CaseName("refuses_blank_path"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::BlankPath),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| Error::BlankPath),
    },
    Case {
        name: CaseName("refuses_blank_param_key"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::BlankParamKey),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| Error::BlankParamKey),
    },
    Case {
        name: CaseName("refuses_param_budget_exceeded"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::ParamBudgetExceeded),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| Error::ParamBudgetExceeded),
    },
    Case {
        name: CaseName("refuses_unknown_import"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::UnknownImport(CoreErrorDetail(Box::from(
                "missing.star",
            )))),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| Error::UnknownImport(ErrorDetail(Box::from("missing.star")))),
    },
    Case {
        name: CaseName("refuses_cyclic_library_imports"),
        word: Word::Refuses,
        input: || EntryInput {
            mode: EntryMode::Live,
            request: Request {
                entries: vec![Entry {
                    id: RuleId::from("demo/r0"),
                    path: ModulePath::from("r0.star"),
                    source: Source::from(
                        "load('a.star', 'X')\nQUERY = query(select.ast('ident', text = X))\n",
                    ),
                    params: BTreeMap::new(),
                }],
                libraries: BTreeMap::from([
                    (
                        ModulePath::from("a.star"),
                        Source::from("load('b.star', 'Y')\nX = Y\n"),
                    ),
                    (
                        ModulePath::from("b.star"),
                        Source::from("load('a.star', 'X')\nY = X\n"),
                    ),
                ]),
            },
        },
        expect: Expect::Error(|| Error::CyclicImport),
    },
    Case {
        name: CaseName("propagates_invalid_export"),
        word: Word::Fails,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::InvalidExport(CoreErrorDetail(Box::from(
                "missing QUERY",
            )))),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| Error::InvalidExport(ErrorDetail(Box::from("missing QUERY")))),
    },
    Case {
        name: CaseName("propagates_binding_fault"),
        word: Word::Fails,
        input: || EntryInput {
            mode: EntryMode::Failing(BindingError::Evaluation(CoreErrorDetail(Box::from(
                "injected evaluation failure",
            )))),
            request: valid_single_request(),
        },
        expect: Expect::Error(|| {
            Error::Evaluation(ErrorDetail(Box::from("injected evaluation failure")))
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input.mode {
        EntryMode::Live => {
            let client = crate::factory::new();
            client.load(input.request)
        }
        EntryMode::Failing(err) => {
            let client = super::factory::new(FailingBinding(err), Off);
            client.load(input.request)
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}
