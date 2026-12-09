//! Shared behavioral contract that every `PathGlobsPort` adapter and fake must pass.

use super::super::interface::PathGlobsPort;
use super::super::types::{Glob, GlobSchema};
use crate::outbound::corpus::types::ListedNumber;
use ryo_language::FilePath;

/// Builds a validated test [`Glob`] from pattern text.
fn validated_glob(pattern: &str) -> Glob {
    Glob::try_from(GlobSchema::from(String::from(pattern))).expect("valid contract glob")
}

/// Runs the shared `PathGlobsPort` contract against any implementation.
pub(crate) fn check(adapter: &impl PathGlobsPort) {
    let rs_glob = validated_glob("src/**/*.rs");
    adapter.parse(&rs_glob).expect("valid glob passes parse");

    let empty = adapter.compile(&[]).expect("empty glob slice compiles");
    let include_rs = adapter.compile(&[rs_glob]).expect("include glob compiles");
    let include_literal = adapter
        .compile(&[validated_glob("src/lib.rs"), validated_glob("tests/a.rs")])
        .expect("literal globs compile");
    let exclude_tests = adapter
        .compile(&[validated_glob("**/test_*.rs")])
        .expect("exclude glob compiles");

    let paths = vec![
        FilePath::from(String::from("README.md")),
        FilePath::from(String::from("src/lib.rs")),
        FilePath::from(String::from("src/nested/mod.rs")),
        FilePath::from(String::from("src/nested/test_mod.rs")),
        FilePath::from(String::from("tests/a.rs")),
    ];

    let mut out = vec![ListedNumber::from(99_u32)];
    adapter.select(&paths, &[&empty], &empty, &mut out);
    assert_eq!(
        out,
        vec![
            ListedNumber::from(0_u32),
            ListedNumber::from(1_u32),
            ListedNumber::from(2_u32),
            ListedNumber::from(3_u32),
            ListedNumber::from(4_u32),
        ],
        "empty include and empty exclude must select every path and clear prior output"
    );

    adapter.select(&paths, &[&include_rs], &exclude_tests, &mut out);
    assert_eq!(
        out,
        vec![ListedNumber::from(1_u32), ListedNumber::from(2_u32)],
        "include src/**/*.rs minus **/test_*.rs must select lib.rs and mod.rs"
    );

    adapter.select(&paths, &[&include_rs, &include_literal], &empty, &mut out);
    assert_eq!(
        out,
        vec![ListedNumber::from(1_u32)],
        "intersection of multiple includes must keep only paths matching all includes"
    );
}
