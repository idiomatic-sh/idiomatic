//! Shared BDD request builders for `ryo_binding_starlark_runtime` acceptance scenarios.

use ryo_bindings::binding::types::{Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

/// Build a valid single-rule Starlark load request.
pub(crate) fn valid_request() -> Request {
    Request {
        entries: vec![ScriptEntry {
            id: "bdd/no-eval".into(),
            path: ScriptFile::from("rules/no_eval.star"),
            source: Source::from(
                "QUERY = query(select.ast(\"call\").has(field(\"callee\", \"ident\", text = \"eval\")))",
            ),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    }
}

/// Build an empty Starlark load request expected to fail validation.
pub(crate) fn empty_request() -> Request {
    Request {
        entries: Vec::new(),
        libraries: BTreeMap::new(),
    }
}
