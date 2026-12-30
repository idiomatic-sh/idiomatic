//! Unit proofs for `validate_load_request` and `validate_multi_load_request`.

use super::errors::BindingError;
use super::types::{
    BindingErrorDetail, BindingLoadRequest, BindingModule, BindingModulePath,
    BindingMultiLoadRequest, BindingParam, BindingParamFlag, BindingParamInt, BindingParamKey,
    BindingParamText, BindingParamValue, BindingRuleEntry, BindingSourceText,
};
use super::validation::{validate_load_request, validate_multi_load_request};
use ryo::query::{Flag, SdkRuleName};

fn sample_entry(rule: &str, path: &str) -> BindingRuleEntry {
    BindingRuleEntry {
        rule_name: SdkRuleName(String::from(rule)),
        entry_module: BindingModule {
            path: BindingModulePath(Box::from(path)),
            source: BindingSourceText(Box::from("query")),
        },
        params: Vec::new(),
    }
}

#[test]
fn validates_well_formed_stage_one_and_multi_requests() {
    let mut entry = sample_entry("r0", "rules/r0.star");
    entry.params = vec![
        BindingParam {
            key: BindingParamKey(Box::from("name")),
            value: BindingParamValue::Text(BindingParamText(Box::from("foo"))),
        },
        BindingParam {
            key: BindingParamKey(Box::from("limit")),
            value: BindingParamValue::Number(BindingParamInt(4_i64)),
        },
        BindingParam {
            key: BindingParamKey(Box::from("strict")),
            value: BindingParamValue::Flag(BindingParamFlag(Flag::Raised)),
        },
        BindingParam {
            key: BindingParamKey(Box::from("names")),
            value: BindingParamValue::TextList(vec![BindingParamText(Box::from("a"))]),
        },
        BindingParam {
            key: BindingParamKey(Box::from("counts")),
            value: BindingParamValue::NumberList(vec![BindingParamInt(1_i64)]),
        },
    ];
    let lib = BindingModule {
        path: BindingModulePath(Box::from("lib/common.star")),
        source: BindingSourceText(Box::from("def helper(): pass")),
    };
    let single = BindingLoadRequest {
        entries: vec![entry.clone()],
        libraries: vec![lib.clone()],
        settings: Vec::new(),
    };
    assert_eq!(validate_load_request(&single), Ok(()));

    let multi = BindingMultiLoadRequest {
        entries: vec![entry],
        libraries: vec![lib],
        hosted_specs: Vec::new(),
    };
    assert_eq!(validate_multi_load_request(&multi), Ok(()));
}

#[test]
fn refuses_empty_blank_and_duplicate_inputs_and_covers_error_variants() {
    assert_eq!(
        validate_load_request(&BindingLoadRequest {
            entries: Vec::new(),
            libraries: Vec::new(),
            settings: Vec::new(),
        }),
        Err(BindingError::EmptyEntries)
    );
    assert_eq!(
        validate_load_request(&BindingLoadRequest {
            entries: vec![sample_entry("   ", "a.star")],
            libraries: Vec::new(),
            settings: Vec::new(),
        }),
        Err(BindingError::BlankRuleName)
    );
    assert_eq!(
        validate_load_request(&BindingLoadRequest {
            entries: vec![sample_entry("dup", "a.star"), sample_entry("dup", "b.star")],
            libraries: Vec::new(),
            settings: Vec::new(),
        }),
        Err(BindingError::DuplicateRuleName)
    );
    assert_eq!(
        validate_load_request(&BindingLoadRequest {
            entries: vec![sample_entry("r0", "   ")],
            libraries: Vec::new(),
            settings: Vec::new(),
        }),
        Err(BindingError::BlankModulePath)
    );
    let lib = BindingModule {
        path: BindingModulePath(Box::from("lib/a.star")),
        source: BindingSourceText(Box::from("")),
    };
    assert_eq!(
        validate_load_request(&BindingLoadRequest {
            entries: vec![sample_entry("r0", "a.star")],
            libraries: vec![lib.clone(), lib],
            settings: Vec::new(),
        }),
        Err(BindingError::DuplicateModulePath)
    );
    let mut blank_param = sample_entry("r0", "a.star");
    blank_param.params.push(BindingParam {
        key: BindingParamKey(Box::from("  ")),
        value: BindingParamValue::Number(BindingParamInt(1_i64)),
    });
    assert_eq!(
        validate_load_request(&BindingLoadRequest {
            entries: vec![blank_param],
            libraries: Vec::new(),
            settings: Vec::new(),
        }),
        Err(BindingError::BlankParamKey)
    );
    let mut dup_param = sample_entry("r0", "a.star");
    dup_param.params.push(BindingParam {
        key: BindingParamKey(Box::from("k")),
        value: BindingParamValue::Number(BindingParamInt(1_i64)),
    });
    dup_param.params.push(BindingParam {
        key: BindingParamKey(Box::from("k")),
        value: BindingParamValue::Number(BindingParamInt(2_i64)),
    });
    assert_eq!(
        validate_load_request(&BindingLoadRequest {
            entries: vec![dup_param],
            libraries: Vec::new(),
            settings: Vec::new(),
        }),
        Err(BindingError::DuplicateParamKey)
    );

    let detail = BindingErrorDetail(Box::from("missing.star"));
    assert_eq!(format!("{detail}"), "missing.star");
    let unknown = BindingError::UnknownImport(detail.clone());
    assert!(matches!(unknown, BindingError::UnknownImport(_)));
    assert_eq!(BindingError::CyclicImport, BindingError::CyclicImport);
    let eval = BindingError::Evaluation(detail.clone());
    assert!(matches!(eval, BindingError::Evaluation(_)));
    let invalid = BindingError::InvalidExport(detail);
    assert!(matches!(invalid, BindingError::InvalidExport(_)));
}
