//! Contract and scan-equality tests for [`PathGlobsGlobsetAdapter`].

use super::adapter::PathGlobsGlobsetAdapter;
use crate::outbound::path_globs::factory::globset as globset_factory;
use crate::outbound::path_globs::fixtures::contract::check;
use crate::outbound::path_globs::fixtures::fake::NoopInstruments;
use crate::outbound::path_globs::interface::PathGlobsPort as _;
use crate::outbound::path_globs::types::{
    Glob, GlobPathOrdinal, GlobSchema, SelectedFiles, SelectionSet, SortedPaths,
};
use globset::{GlobBuilder, GlobSetBuilder};
use instrumentation::recording::Recorder;
use ryo_language::FilePath;

/// Parses a valid test glob through `Glob::try_from`.
fn glob(pattern: &str) -> Glob {
    Glob::try_from(GlobSchema::from(String::from(pattern))).expect("valid test glob")
}

/// Plain linear `globset` scan used as the ground truth for fast-path equivalence tests.
fn reference_scan(
    paths: &[FilePath],
    include_groups: &[&[&str]],
    excludes: &[&str],
) -> Vec<GlobPathOrdinal> {
    let build_set = |patterns: &[&str]| {
        let mut builder = GlobSetBuilder::new();
        for pattern in patterns {
            let _builder = builder.add(
                GlobBuilder::new(pattern)
                    .literal_separator(true)
                    .build()
                    .expect("valid pattern"),
            );
        }
        builder.build().expect("build reference set")
    };
    let inc_sets: Vec<_> = include_groups
        .iter()
        .map(|group| (group.is_empty(), build_set(group)))
        .collect();
    let exc_set = build_set(excludes);
    paths
        .iter()
        .enumerate()
        .filter(|(_, path)| {
            inc_sets
                .iter()
                .all(|(empty, set)| *empty || set.is_match(path.as_ref()))
                && !exc_set.is_match(path.as_ref())
        })
        .map(|(idx, _)| GlobPathOrdinal::from(u32::try_from(idx).expect("fits u32")))
        .collect()
}

#[test]
fn passes_contract() {
    let adapter = PathGlobsGlobsetAdapter::new(NoopInstruments);
    check(&adapter);

    let via_factory = globset_factory(NoopInstruments);
    check(&via_factory);
}

#[test]
fn literal_and_prefix_fast_paths_match_linear_scan() {
    let recorder = Recorder::default();
    let adapter = PathGlobsGlobsetAdapter::new(recorder.clone());

    let mut paths: Vec<FilePath> = (0_usize..200_usize)
        .map(|index| FilePath::from(format!("pkg/mod_{index:03}/file.rs")))
        .collect();
    paths.push(FilePath::from(String::from("pkg/mod_010/file.rs")));
    paths.push(FilePath::from(String::from("src/app/main.rs")));
    paths.push(FilePath::from(String::from("src/app/test_main.rs")));
    paths.push(FilePath::from(String::from("src/lib.rs")));
    paths.push(FilePath::from(String::from("tests/smoke.rs")));
    let paths = SortedPaths::from(paths);

    let cases: &[(&[&[&str]], &[&str])] = &[
        (&[&["src/lib.rs", "pkg/mod_010/file.rs"]], &[]),
        (&[&["src/**/*.rs"]], &["**/test_*.rs"]),
        (
            &[&["pkg/mod_01*/**/*.rs", "src/app/*.rs"]],
            &["src/app/test_*.rs"],
        ),
        (&[&[], &["src/**/*.rs"]], &["src/lib.rs"]),
        (&[&["src/app/main.rs"], &["src/**/*.rs"]], &[]),
    ];

    let mut actual = Vec::new();
    for &(include_groups, excludes) in cases {
        let compiled_includes: Vec<_> = include_groups
            .iter()
            .map(|group| {
                let globs: Vec<Glob> = group.iter().map(|pattern| glob(pattern)).collect();
                adapter.compile(&globs).expect("compile include group")
            })
            .collect();
        let include_refs: Vec<_> = compiled_includes.iter().collect();
        let exclude_globs: Vec<Glob> = excludes.iter().map(|pattern| glob(pattern)).collect();
        let compiled_exclude = adapter.compile(&exclude_globs).expect("compile excludes");

        adapter.select(&paths, &include_refs, &compiled_exclude, &mut actual);
        let expected = reference_scan(paths.as_ref(), include_groups, excludes);
        assert_eq!(
            SelectedFiles(actual.clone()),
            SelectedFiles(expected.clone()),
            "fast select disagreed with linear scan for includes={include_groups:?}, excludes={excludes:?}"
        );
        assert_eq!(SelectionSet(actual.clone()).0, expected);
    }

    let snapshot = recorder.snapshot().expect("balanced path_globs spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread_snap| thread_snap.points.contains_key("path_globs.select")),
        "recorder must capture path_globs.select"
    );
}
