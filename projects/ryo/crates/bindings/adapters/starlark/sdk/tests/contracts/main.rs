//! External contract suite proving `ryo_binding_starlark::factory::new` loads Starlark rules cleanly.

use ryo_binding_starlark::rules::{
    Client as _, Entry, Error, ErrorDetail, ModulePath, ParamKey, ParamNumber, ParamText,
    ParamValue, Request, Source,
};
use std::collections::BTreeMap;

#[test]
fn public_sdk_loads_single_file_and_nested_params_cleanly() {
    let client = ryo_binding_starlark::factory::new();
    let cfg = BTreeMap::from([
        (ParamKey::from("limit"), ParamValue::from(1_i64)),
        (
            ParamKey::from("names"),
            ParamValue::List(vec![ParamValue::from("eval")]),
        ),
    ]);
    let rules = client
        .load(Request {
            entries: vec![Entry {
                id: "demo/no-eval".into(),
                path: ModulePath::from("rules/no_eval.star"),
                source: Source::from(
                    "load('lib/shared.star', 'TARGET')\n\
                     QUERY = query(select.lang('rust').ast(TARGET, text = params['cfg']['names']))\n",
                ),
                params: BTreeMap::from([(ParamKey::from("cfg"), ParamValue::Map(cfg))]),
            }],
            libraries: BTreeMap::from([(
                ModulePath::from("lib/shared.star"),
                Source::from("TARGET = 'ident'\n"),
            )]),
        })
        .expect("valid Starlark script loads");
    assert_eq!(rules.len(), 1_usize);
    assert_eq!(rules[0].id.0.as_ref(), "demo/no-eval");
}

#[test]
fn public_sdk_refuses_empty_requests_and_unknown_imports() {
    let client = ryo_binding_starlark::factory::new();
    assert_eq!(
        client.load(Request {
            entries: Vec::new(),
            libraries: BTreeMap::new(),
        }),
        Err(Error::EmptyEntries)
    );
    let err = client.load(Request {
        entries: vec![Entry {
            id: "demo/missing".into(),
            path: ModulePath::from("r0.star"),
            source: Source::from(
                "load('missing.star', 'X')\nQUERY = query(select.ast('ident', text = X))\n",
            ),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    });
    assert!(matches!(err, Err(Error::UnknownImport(_))));
}

#[test]
fn public_sdk_surface_exposes_zero_internal_binding_or_runtime_types() {
    let exported_type_names = [
        core::any::type_name::<Request>(),
        core::any::type_name::<Entry>(),
        core::any::type_name::<ModulePath>(),
        core::any::type_name::<Source>(),
        core::any::type_name::<ParamKey>(),
        core::any::type_name::<ParamText>(),
        core::any::type_name::<ParamNumber>(),
        core::any::type_name::<ParamValue>(),
        core::any::type_name::<Error>(),
        core::any::type_name::<ErrorDetail>(),
    ];
    for name in exported_type_names {
        assert!(
            name.starts_with("ryo_binding_starlark::"),
            "public SDK type must be owned by ryo_binding_starlark: {name}"
        );
        assert!(
            !name.contains("ryo_bindings") && !name.contains("ryo_binding_starlark_runtime"),
            "public SDK type leaked internal crate type: {name}"
        );
    }

    // Verify zero-fallback iterative ParamValue::clone on empty and deeply nested trees.
    assert_eq!(
        ParamValue::List(Vec::new()).clone(),
        ParamValue::List(Vec::new())
    );
    assert_eq!(
        ParamValue::Map(BTreeMap::new()).clone(),
        ParamValue::Map(BTreeMap::new())
    );
    let mut nested = ParamValue::from("leaf");
    for idx in 0_usize..128_usize {
        nested = if idx % 2_usize == 0_usize {
            ParamValue::List(vec![nested, ParamValue::True, ParamValue::False])
        } else {
            ParamValue::Map(BTreeMap::from([(ParamKey::from("k"), nested)]))
        };
    }
    assert_eq!(nested.clone(), nested);
}
