//! Contract tests proving `BindingServicePort`, `Request`, `ScriptEntry`, and `LoadedRules` wiring.

use super::errors::BindingError;
use super::interface::BindingServicePort;
use super::types::{LoadedRules, ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source};
use ryo::query::RuleId;
use std::collections::BTreeMap;

struct EmptyBindingStub;

impl BindingServicePort for EmptyBindingStub {
    fn load(&self, request: Request) -> Result<LoadedRules, BindingError> {
        if request.entries.is_empty() {
            return Err(BindingError::EmptyEntries);
        }
        Ok(LoadedRules(Vec::new()))
    }
}

#[test]
fn binding_port_accepts_populated_request_and_rejects_empty_request() {
    let binding = EmptyBindingStub;

    let empty = Request {
        entries: Vec::new(),
        libraries: BTreeMap::new(),
    };
    assert_eq!(binding.load(empty), Err(BindingError::EmptyEntries));

    let populated = Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("test/rule"),
            path: ScriptFile::from("rules/example.star"),
            source: Source::from("rule = 1"),
            params: BTreeMap::from([(ParamKey::from("flag"), ParamValue::True)]),
        }],
        libraries: BTreeMap::from([(
            ScriptFile::from("lib/helpers.star"),
            Source::from("HELPER = 1"),
        )]),
    };
    assert_eq!(binding.load(populated), Ok(LoadedRules(Vec::new())));
}
