//! Public contract checks for `idiomatic-sh-ryo-bindings` request validation.

use instrumentation::Off;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{
    ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source,
};
use ryo_bindings::validation::interface::ValidationServicePort as _;
use std::collections::BTreeMap;

#[test]
fn public_contract() {
    let service = ryo_bindings::factory::new(Off);
    let empty = Request {
        entries: Vec::new(),
        libraries: BTreeMap::new(),
    };
    assert_eq!(service.validate(&empty), Err(BindingError::EmptyEntries));

    let valid = Request {
        entries: vec![ScriptEntry {
            id: "demo/r0".into(),
            path: ScriptFile::from("rules/r0.star"),
            source: Source::from("QUERY = query(select.ast(\"ident\"))"),
            params: BTreeMap::from([(ParamKey::from("target"), ParamValue::from("eval"))]),
        }],
        libraries: BTreeMap::new(),
    };
    assert_eq!(service.validate(&valid), Ok(()));
}
