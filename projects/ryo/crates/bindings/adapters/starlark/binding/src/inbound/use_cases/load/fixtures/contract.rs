//! Shared behavioral contract verifying `LoadUseCase` success and empty-request refusal.

use super::super::errors::LoadError;
use super::super::interface::LoadUseCase;
use super::super::types::{PackReport as LoadReport, PackRequest as LoadRequest};
use crate::cases::{Case, CaseName, Expect, Word};
use ryo::query::select::{Query, Selector};
use ryo::query::{Rule, RuleId};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{ErrorDetail, Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

/// Shared contract cases executed against any [`LoadUseCase`] implementation.
pub(crate) const CASES: &[Case<LoadRequest, LoadReport, LoadError>] = &[
    Case {
        name: CaseName("valid-starlark-entry"),
        word: Word::Succeeds,
        input: || LoadRequest {
            request: Request {
                entries: vec![ScriptEntry {
                    id: RuleId::from("contract/r0"),
                    path: ScriptFile::from("rules/r0.star"),
                    source: Source::from("QUERY = query(select.ast(\"ident\"))"),
                    params: BTreeMap::new(),
                }],
                libraries: BTreeMap::new(),
            },
        },
        expect: Expect::Value(|| LoadReport {
            rules: vec![Rule {
                id: RuleId::from("contract/r0"),
                query: Query::of(Selector::ast("ident")),
            }],
        }),
    },
    Case {
        name: CaseName("empty-entries-refused"),
        word: Word::Refuses,
        input: || LoadRequest {
            request: Request {
                entries: Vec::new(),
                libraries: BTreeMap::new(),
            },
        },
        expect: Expect::Error(|| LoadError::Binding(BindingError::EmptyEntries)),
    },
    Case {
        name: CaseName("missing-query-export-fails"),
        word: Word::Fails,
        input: || LoadRequest {
            request: Request {
                entries: vec![ScriptEntry {
                    id: RuleId::from("contract/missing"),
                    path: ScriptFile::from("rules/missing.star"),
                    source: Source::from("X = 1\n"),
                    params: BTreeMap::new(),
                }],
                libraries: BTreeMap::new(),
            },
        },
        expect: Expect::Error(|| {
            LoadError::Binding(BindingError::InvalidExport(ErrorDetail(Box::from(
                "missing top-level `QUERY` export",
            ))))
        }),
    },
];

/// Run one contract request through the supplied [`LoadUseCase`] implementation.
pub(crate) fn check(
    subject: &impl LoadUseCase,
    request: LoadRequest,
) -> Result<LoadReport, LoadError> {
    subject.load(request)
}
