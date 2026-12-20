//! Shared behavioral contract that every `PathGlobsOutboundPort` adapter and fake must pass.

use super::super::interface::PathGlobsOutboundPort;
use super::super::types::SelectedGlobPaths;
use crate::outbound::path_globs::types::{Glob, GlobPathOrdinal, GlobSchema, SortedPaths};
use ryo_language::author::types::FilePath;

/// Runs the shared `PathGlobsOutboundPort` contract against any implementation.
pub(crate) fn check(adapter: &impl PathGlobsOutboundPort) {
    let rs_glob =
        Glob::try_from(GlobSchema::from(String::from("src/**/*.txt"))).expect("valid glob");
    adapter.parse(&rs_glob).expect("valid glob passes parse");

    let empty = adapter.compile(&[]).expect("empty glob slice compiles");
    let include_rs = adapter.compile(&[rs_glob]).expect("include glob compiles");
    let include_literal = adapter
        .compile(&[
            Glob::try_from(GlobSchema::from(String::from("src/lib.txt"))).expect("valid glob"),
            Glob::try_from(GlobSchema::from(String::from("tests/a.txt"))).expect("valid glob"),
        ])
        .expect("literal globs compile");
    let exclude_tests = adapter
        .compile(&[
            Glob::try_from(GlobSchema::from(String::from("**/test_*.txt"))).expect("valid glob"),
        ])
        .expect("exclude glob compiles");

    let paths = SortedPaths::from(vec![
        FilePath::from(String::from("tests/a.txt")),
        FilePath::from(String::from("README.md")),
        FilePath::from(String::from("src/nested/test_mod.txt")),
        FilePath::from(String::from("src/lib.txt")),
        FilePath::from(String::from("src/nested/mod.txt")),
        FilePath::from(String::from("src/lib.txt")),
    ]);

    let mut out = SelectedGlobPaths(vec![GlobPathOrdinal::from(99_u32)]);
    adapter.select(&paths, &[&empty], &empty, &mut out);
    assert_eq!(
        out,
        vec![
            GlobPathOrdinal::from(0_u32),
            GlobPathOrdinal::from(1_u32),
            GlobPathOrdinal::from(2_u32),
            GlobPathOrdinal::from(3_u32),
            GlobPathOrdinal::from(4_u32),
        ],
        "empty include and empty exclude must select every path and clear prior output"
    );

    adapter.select(&paths, &[&include_rs], &exclude_tests, &mut out);
    assert_eq!(
        out,
        vec![GlobPathOrdinal::from(1_u32), GlobPathOrdinal::from(2_u32)],
        "include src/**/*.txt minus **/test_*.txt must select lib.txt and mod.txt"
    );

    adapter.select(&paths, &[&include_rs, &include_literal], &empty, &mut out);
    assert_eq!(
        out,
        vec![GlobPathOrdinal::from(1_u32)],
        "intersection of multiple includes must keep only paths matching all includes"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
