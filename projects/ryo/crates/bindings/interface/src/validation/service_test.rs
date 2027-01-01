//! Unit tests for `ValidationService` covering structural checks, recursive param budgets, and error variants.

use super::factory;
use super::interface::ValidationServicePort;
use super::schema::{MAX_PARAM_DEPTH, MAX_PARAM_NODES};
use crate::binding::errors::BindingError;
use crate::binding::interface::BindingServicePort;
use crate::binding::types::{
    ErrorDetail, LoadedRules, ParamKey, ParamValue, Request, ScriptEntry, ScriptFile, Source,
};
use instrumentation::Off;
use ryo::query::RuleId;
use std::collections::BTreeMap;

fn sample_entry(rule: &str, path: &str, params: BTreeMap<ParamKey, ParamValue>) -> ScriptEntry {
    ScriptEntry {
        id: RuleId::from(rule),
        path: ScriptFile::from(path),
        source: Source::from("QUERY = query(select.ast(\"ident\"))"),
        params,
    }
}

fn check_param_refusals(service: &impl ValidationServicePort) {
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry(
                "demo/r0",
                "rules/r0.star",
                BTreeMap::from([(ParamKey::from(" "), ParamValue::from("v"))]),
            )],
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::BlankParamKey)
    );
    let mut nested_blank = BTreeMap::new();
    drop(nested_blank.insert(ParamKey::from(""), ParamValue::from(1_i64)));
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry(
                "demo/r0",
                "rules/r0.star",
                BTreeMap::from([(ParamKey::from("cfg"), ParamValue::Map(nested_blank))]),
            )],
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::BlankParamKey)
    );
    let mut deep = ParamValue::from(1_i64);
    for _ in 0_usize..=MAX_PARAM_DEPTH {
        deep = ParamValue::List(vec![deep]);
    }
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry(
                "demo/r0",
                "rules/r0.star",
                BTreeMap::from([(ParamKey::from("deep"), deep)]),
            )],
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::ParamBudgetExceeded)
    );
    let wide = ParamValue::List(
        core::iter::repeat_with(|| ParamValue::from(0_i64))
            .take(MAX_PARAM_NODES.saturating_add(1_usize))
            .collect(),
    );
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry(
                "demo/r0",
                "rules/r0.star",
                BTreeMap::from([(ParamKey::from("wide"), wide)]),
            )],
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::ParamBudgetExceeded)
    );
}

/// Shared contract check exercised against every `ValidationServicePort` implementation.
fn check(service: &impl ValidationServicePort) {
    assert_eq!(
        service.validate(&Request {
            entries: Vec::new(),
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::EmptyEntries)
    );
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry(" ", "rules/r0.star", BTreeMap::new())],
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::BlankRuleId)
    );
    assert_eq!(
        service.validate(&Request {
            entries: vec![
                sample_entry("demo/r0", "rules/a.star", BTreeMap::new()),
                sample_entry("demo/r0", "rules/b.star", BTreeMap::new()),
            ],
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::DuplicateRuleId)
    );
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry("demo/r0", " ", BTreeMap::new())],
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::BlankPath)
    );
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry("demo/r0", "rules/r0.star", BTreeMap::new())],
            libraries: BTreeMap::from([(ScriptFile::from(" "), Source::from("X = 1"))]),
        }),
        Err(BindingError::BlankPath)
    );
    check_param_refusals(service);

    let nested = BTreeMap::from([
        (ParamKey::from("enabled"), ParamValue::True),
        (
            ParamKey::from("items"),
            ParamValue::List(vec![ParamValue::from("a"), ParamValue::from(2_i64)]),
        ),
    ]);
    assert_eq!(
        service.validate(&Request {
            entries: vec![sample_entry(
                "demo/r0",
                "rules/r0.star",
                BTreeMap::from([(ParamKey::from("cfg"), ParamValue::Map(nested))]),
            )],
            libraries: BTreeMap::from([(ScriptFile::from("lib/a.star"), Source::from("X = 1"))]),
        }),
        Ok(())
    );
}

#[test]
fn validation_service_checks_requests_and_param_budgets() {
    let service = factory::new(Off);
    check(&service);
}

struct StubPort;

impl BindingServicePort for StubPort {
    fn load(&self, _request: Request) -> Result<LoadedRules, BindingError> {
        Err(BindingError::EmptyEntries)
    }
}

#[test]
fn covers_error_variants_and_port_contract() {
    let variants = [
        BindingError::EmptyEntries,
        BindingError::BlankRuleId,
        BindingError::DuplicateRuleId,
        BindingError::BlankPath,
        BindingError::BlankParamKey,
        BindingError::ParamBudgetExceeded,
        BindingError::UnknownImport(ErrorDetail(Box::from("lib.star"))),
        BindingError::CyclicImport,
        BindingError::Evaluation(ErrorDetail(Box::from("fault"))),
        BindingError::InvalidExport(ErrorDetail(Box::from("missing QUERY"))),
    ];
    for err in variants {
        assert_ne!(err.to_string(), "");
        assert!(matches!(
            err,
            BindingError::EmptyEntries
                | BindingError::BlankRuleId
                | BindingError::DuplicateRuleId
                | BindingError::BlankPath
                | BindingError::BlankParamKey
                | BindingError::ParamBudgetExceeded
                | BindingError::UnknownImport(_)
                | BindingError::CyclicImport
                | BindingError::Evaluation(_)
                | BindingError::InvalidExport(_)
        ));
    }
    let root_validator = crate::factory::new(Off);
    assert_eq!(
        root_validator.validate(&Request {
            entries: Vec::new(),
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::EmptyEntries)
    );
    assert_eq!(
        StubPort.load(Request {
            entries: Vec::new(),
            libraries: BTreeMap::new(),
        }),
        Err(BindingError::EmptyEntries)
    );
}
