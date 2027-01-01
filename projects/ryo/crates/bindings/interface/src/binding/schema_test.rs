//! Unit tests proving `ErrorDetail` display, ergonomic `From` impls, and iterative `ParamValue` clone/drop.

use super::types::{ErrorDetail, ParamKey, ParamNumber, ParamText, ParamValue, ScriptFile, Source};
use std::collections::BTreeMap;

#[test]
fn formats_error_detail_converts_ergonomically_and_clones_nested_param_values_iteratively() {
    let detail = ErrorDetail(Box::from("unexpected syntax"));
    assert_eq!(detail.to_string(), "unexpected syntax");

    assert_eq!(
        ScriptFile::from("rules/a.star"),
        ScriptFile::from(String::from("rules/a.star"))
    );
    assert_eq!(Source::from("X = 1"), Source::from(String::from("X = 1")));
    assert_eq!(ParamKey::from("k"), ParamKey::from(String::from("k")));
    assert_eq!(ParamText::from("v"), ParamText::from(String::from("v")));
    assert_eq!(ParamNumber::from(7_i64), ParamNumber(7_i64));
    assert_eq!(ParamValue::from("v"), ParamValue::from(String::from("v")));
    assert_eq!(
        ParamValue::from(7_i64),
        ParamValue::Number(ParamNumber(7_i64))
    );

    let map = BTreeMap::from([
        (ParamKey::from("flag"), ParamValue::True),
        (
            ParamKey::from("items"),
            ParamValue::List(vec![ParamValue::from("alpha"), ParamValue::from(7_i64)]),
        ),
    ]);
    let value = ParamValue::Map(map);
    assert_eq!(value.clone(), value);

    let mut deep = ParamValue::from(0_i64);
    for _ in 0_usize..256_usize {
        deep = ParamValue::List(vec![deep]);
    }
    let cloned = deep.clone();
    assert_eq!(cloned, deep);
}
