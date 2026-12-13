//! Unit tests for `TargetsService` resolution and reach classification.

use super::interface::Targets as _;
use super::service::TargetsService;
use super::types::{TargetReach, WrittenTarget};
use crate::author::types::SourcePath;
use ryo_table::NameText;

/// Resolves `written` against `located` and compares with `expected`.
fn assert_resolved(located: &str, written: &str, expected: &str) {
    let resolved = super::service::TargetResolutionService::new(&instrumentation::Off)
        .resolve_target(
            SourcePath::from(located),
            WrittenTarget(NameText::from(written)),
        );
    assert_eq!(
        resolved,
        super::service::TargetResolutionService::owned(instrumentation::Off).resolve_target(
            SourcePath::from(located),
            WrittenTarget(NameText::from(written))
        ),
        "owned and borrowed kits must resolve the same target"
    );
    assert_eq!(
        resolved,
        TargetsService.resolve_target(
            SourcePath::from(located),
            WrittenTarget(NameText::from(written))
        ),
        "link resolution must be identical for callers using the stateless API"
    );
    assert_eq!(
        resolved.as_ref(),
        expected,
        "target {written} from {located} should resolve to {expected}"
    );
}

#[test]
fn a_path_is_resolved_against_the_directory_of_the_file() {
    assert_resolved("docs/a.txt", "../guide.txt#setup", "guide.txt#setup");
}

#[test]
fn a_path_beside_the_file_stays_in_its_directory() {
    assert_resolved("docs/a.txt", "./b/c.txt", "docs/b/c.txt");
}

#[test]
fn a_path_from_the_root_is_the_root_of_the_run() {
    assert_resolved("docs/a.txt", "/README.txt", "README.txt");
}

#[test]
fn a_file_at_the_root_resolves_beside_itself() {
    assert_resolved("a.txt", "b.txt", "b.txt");
}

#[test]
fn a_fragment_alone_names_a_place_in_the_file() {
    assert_resolved("docs/a.txt", "#top", "docs/a.txt#top");
}

#[test]
fn a_target_with_a_scheme_stays_as_written() {
    assert_resolved(
        "docs/a.txt",
        "https://example.org/x",
        "https://example.org/x",
    );
}

#[test]
fn a_target_with_a_host_stays_as_written() {
    assert_resolved("docs/a.txt", "//cdn.example/x", "//cdn.example/x");
}

#[test]
fn a_colon_after_a_digit_first_is_no_scheme() {
    assert_resolved("docs/a.txt", "1a:b", "docs/1a:b");
}

#[test]
fn a_path_that_leaves_the_run_says_so() {
    assert_resolved("a.txt", "../x.txt", "../x.txt");
}

#[test]
fn a_query_stays_as_written() {
    assert_resolved("a.txt", "b.txt?raw=1", "b.txt?raw=1");
}

#[test]
fn an_empty_target_stays_empty() {
    assert_resolved("a.txt", "", "");
}

#[test]
fn a_path_reaches_inside_the_run() {
    assert_eq!(
        TargetsService.reach_of(WrittenTarget(NameText::from("docs/a.txt#setup"))),
        TargetReach::Inside,
        "relative path reaches inside"
    );
}

#[test]
fn a_fragment_alone_reaches_inside_the_run() {
    assert_eq!(
        TargetsService.reach_of(WrittenTarget(NameText::from("#top"))),
        TargetReach::Inside,
        "fragment reaches inside"
    );
}

#[test]
fn a_scheme_reaches_outside_the_run() {
    assert_eq!(
        TargetsService.reach_of(WrittenTarget(NameText::from("https://cdn.example/"))),
        TargetReach::Outside,
        "scheme URL reaches outside"
    );
}

#[test]
fn a_host_reaches_outside_the_run() {
    assert_eq!(
        TargetsService.reach_of(WrittenTarget(NameText::from("//cdn.example/x.txt"))),
        TargetReach::Outside,
        "scheme-relative host reaches outside"
    );
}
