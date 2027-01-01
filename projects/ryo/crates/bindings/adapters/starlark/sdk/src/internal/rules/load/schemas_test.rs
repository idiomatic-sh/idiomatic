//! Boundary schema conversion tests for `RequestSchema`.

use super::{RequestSchema, RequestSchemaError};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::public::rules::types::{Entry, ModulePath, ParamKey, ParamValue, Request, Source};
use ryo::query::RuleId;
use ryo_bindings::binding::types::{
    ParamKey as CoreParamKey, ParamValue as CoreParamValue, Request as CoreRequest,
    ScriptEntry as CoreEntry, ScriptFile as CoreScriptPath, Source as CoreSource,
};
use std::collections::BTreeMap;

type Input = RequestSchema;
type Value = CoreRequest;
type Failure = RequestSchemaError;

fn valid_schema() -> RequestSchema {
    let nested = BTreeMap::from([
        (ParamKey::from("flag"), ParamValue::True),
        (
            ParamKey::from("items"),
            ParamValue::List(vec![ParamValue::from("alpha"), ParamValue::from(7_i64)]),
        ),
    ]);
    RequestSchema {
        request: Request {
            entries: vec![Entry {
                id: RuleId::from("demo/r0"),
                path: ModulePath::from("rules/r0.star"),
                source: Source::from("QUERY = query(select.ast('ident'))\n"),
                params: BTreeMap::from([(ParamKey::from("cfg"), ParamValue::Map(nested))]),
            }],
            libraries: BTreeMap::from([(
                ModulePath::from("lib/common.star"),
                Source::from("NAME = 'x'\n"),
            )]),
        },
    }
}

fn expected_core_request() -> CoreRequest {
    let expected_map = BTreeMap::from([
        (CoreParamKey::from("flag"), CoreParamValue::True),
        (
            CoreParamKey::from("items"),
            CoreParamValue::List(vec![
                CoreParamValue::from("alpha"),
                CoreParamValue::from(7_i64),
            ]),
        ),
    ]);
    CoreRequest {
        entries: vec![CoreEntry {
            id: RuleId::from("demo/r0"),
            path: CoreScriptPath::from("rules/r0.star"),
            source: CoreSource::from("QUERY = query(select.ast('ident'))\n"),
            params: BTreeMap::from([(
                CoreParamKey::from("cfg"),
                CoreParamValue::Map(expected_map),
            )]),
        }],
        libraries: BTreeMap::from([(
            CoreScriptPath::from("lib/common.star"),
            CoreSource::from("NAME = 'x'\n"),
        )]),
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("valid_request_with_nested_params_and_libraries"),
        word: Word::Succeeds,
        input: valid_schema,
        expect: Expect::Value(expected_core_request),
    },
    Case {
        name: CaseName("empty_entries_refused"),
        word: Word::Refuses,
        input: || RequestSchema {
            request: Request {
                entries: Vec::new(),
                libraries: BTreeMap::new(),
            },
        },
        expect: Expect::Error(|| RequestSchemaError::EmptyEntries),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    CoreRequest::try_from(input)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
