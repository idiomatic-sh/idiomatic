//! Unit tests for `ValidationService` covering structural checks and recursive param budgets.

use super::factory;
use super::interface::ValidationServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo::query::RuleId;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source};
use ryo_bindings::validation::schema::{MAX_PARAM_DEPTH, MAX_PARAM_NODES};
use std::collections::BTreeMap;

/// Input selector for table-driven validation proofs.
#[derive(Clone, Copy)]
enum ValidationInput {
    Valid,
    EmptyEntries,
    BlankRuleId,
    DuplicateRuleId,
    BlankEntryPath,
    BlankLibraryPath,
    BlankTopParamKey,
    BlankNestedParamKey,
    DepthExceeded,
    NodesExceeded,
}

type Input = ValidationInput;
type Value = ();
type Failure = BindingError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        word: Word::Succeeds,
        name: CaseName("accepts_nested_valid_request"),
        input: || ValidationInput::Valid,
        expect: Expect::Value(|| ()),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_empty_entries"),
        input: || ValidationInput::EmptyEntries,
        expect: Expect::Error(|| BindingError::EmptyEntries),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_blank_rule_id"),
        input: || ValidationInput::BlankRuleId,
        expect: Expect::Error(|| BindingError::BlankRuleId),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_duplicate_rule_id"),
        input: || ValidationInput::DuplicateRuleId,
        expect: Expect::Error(|| BindingError::DuplicateRuleId),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_blank_entry_path"),
        input: || ValidationInput::BlankEntryPath,
        expect: Expect::Error(|| BindingError::BlankPath),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_blank_library_path"),
        input: || ValidationInput::BlankLibraryPath,
        expect: Expect::Error(|| BindingError::BlankPath),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_blank_top_param_key"),
        input: || ValidationInput::BlankTopParamKey,
        expect: Expect::Error(|| BindingError::BlankParamKey),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_blank_nested_param_key"),
        input: || ValidationInput::BlankNestedParamKey,
        expect: Expect::Error(|| BindingError::BlankParamKey),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_param_depth_exceeded"),
        input: || ValidationInput::DepthExceeded,
        expect: Expect::Error(|| BindingError::ParamBudgetExceeded),
    },
    Case {
        word: Word::Refuses,
        name: CaseName("rejects_param_nodes_exceeded"),
        input: || ValidationInput::NodesExceeded,
        expect: Expect::Error(|| BindingError::ParamBudgetExceeded),
    },
];

fn sample_entry(rule: &str, path: &str, params: BTreeMap<ParamKey, ParamValue>) -> ScriptEntry {
    ScriptEntry {
        id: RuleId::from(rule),
        path: ScriptFile::from(path),
        source: Source::from("QUERY = query(select.ast(\"ident\"))"),
        params,
    }
}

fn build_request(kind: ValidationInput) -> Request {
    match kind {
        ValidationInput::Valid => {
            let nested = BTreeMap::from([
                (ParamKey::from("enabled"), ParamValue::True),
                (
                    ParamKey::from("items"),
                    ParamValue::List(vec![ParamValue::from("a"), ParamValue::from(2_i64)]),
                ),
            ]);
            Request {
                entries: vec![sample_entry(
                    "demo/r0",
                    "rules/r0.star",
                    BTreeMap::from([(ParamKey::from("cfg"), ParamValue::Map(nested))]),
                )],
                libraries: BTreeMap::from([(ScriptFile::from("lib/a.star"), Source::from("X = 1"))]),
            }
        }
        ValidationInput::EmptyEntries => Request {
            entries: Vec::new(),
            libraries: BTreeMap::new(),
        },
        ValidationInput::BlankRuleId => Request {
            entries: vec![sample_entry(" ", "rules/r0.star", BTreeMap::new())],
            libraries: BTreeMap::new(),
        },
        ValidationInput::DuplicateRuleId => Request {
            entries: vec![
                sample_entry("demo/r0", "rules/a.star", BTreeMap::new()),
                sample_entry("demo/r0", "rules/b.star", BTreeMap::new()),
            ],
            libraries: BTreeMap::new(),
        },
        ValidationInput::BlankEntryPath => Request {
            entries: vec![sample_entry("demo/r0", " ", BTreeMap::new())],
            libraries: BTreeMap::new(),
        },
        ValidationInput::BlankLibraryPath => Request {
            entries: vec![sample_entry("demo/r0", "rules/r0.star", BTreeMap::new())],
            libraries: BTreeMap::from([(ScriptFile::from(" "), Source::from("X = 1"))]),
        },
        ValidationInput::BlankTopParamKey => Request {
            entries: vec![sample_entry(
                "demo/r0",
                "rules/r0.star",
                BTreeMap::from([(ParamKey::from(" "), ParamValue::from("v"))]),
            )],
            libraries: BTreeMap::new(),
        },
        ValidationInput::BlankNestedParamKey => {
            let mut nested_blank = BTreeMap::new();
            drop(nested_blank.insert(ParamKey::from(""), ParamValue::from(1_i64)));
            Request {
                entries: vec![sample_entry(
                    "demo/r0",
                    "rules/r0.star",
                    BTreeMap::from([(ParamKey::from("cfg"), ParamValue::Map(nested_blank))]),
                )],
                libraries: BTreeMap::new(),
            }
        }
        ValidationInput::DepthExceeded => {
            let mut deep = ParamValue::from(1_i64);
            for _ in 0_usize..=MAX_PARAM_DEPTH {
                deep = ParamValue::List(vec![deep]);
            }
            Request {
                entries: vec![sample_entry(
                    "demo/r0",
                    "rules/r0.star",
                    BTreeMap::from([(ParamKey::from("deep"), deep)]),
                )],
                libraries: BTreeMap::new(),
            }
        }
        ValidationInput::NodesExceeded => {
            let wide = ParamValue::List(
                core::iter::repeat_with(|| ParamValue::from(0_i64))
                    .take(MAX_PARAM_NODES.saturating_add(1_usize))
                    .collect(),
            );
            Request {
                entries: vec![sample_entry(
                    "demo/r0",
                    "rules/r0.star",
                    BTreeMap::from([(ParamKey::from("wide"), wide)]),
                )],
                libraries: BTreeMap::new(),
            }
        }
    }
}

fn check(service: &impl ValidationServicePort) {
    assert_eq!(service.validate(&build_request(ValidationInput::Valid)), Ok(()));
    assert_eq!(
        service.validate(&build_request(ValidationInput::EmptyEntries)),
        Err(BindingError::EmptyEntries)
    );
}

fn subject(input: ValidationInput) -> Result<(), BindingError> {
    let service = factory::new(Off);
    service.validate(&build_request(input))
}

#[test]
fn succeeds() {
    check(&factory::new(Off));
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
