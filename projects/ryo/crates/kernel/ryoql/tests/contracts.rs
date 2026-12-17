//! External reader for original Ruff documents.
#![cfg(test)]
use instrumentation::Off;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use std::ffi::OsStr;
use std::path::Path;

#[path = "suites/contracts.rs"]
mod suites;
mod support;

#[test]
fn reads_the_shipped_log009_root_and_all_twelve_reachable_fragments() {
    let parser = support::syntax::builder::reader(Off);
    let root = include_str!("fixtures/check/django/rule.ryoql");
    let program = parser
        .read(QueryView::from(root))
        .expect("valid shipped LOG009 root");
    assert_eq!(program.emit.step.0.to_string(), "violations");
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/check/django/fragments");
    let mut parsed = Vec::new();
    for entry in std::fs::read_dir(directory).expect("original fixture directory") {
        let entry = entry.expect("fixture entry");
        let file = entry.path();
        let name = file
            .file_stem()
            .and_then(OsStr::to_str)
            .expect("UTF-8 fragment");
        let source = std::fs::read_to_string(&file).expect("original source");
        let fragment = parser
            .read_fragment(
                &QuerySourceId::from(QueryView::from(name)),
                QueryView::from(source.as_str()),
            )
            .expect("valid shipped fragment");
        assert_ne!(fragment.steps.as_slice(), &[]);
        parsed.push(name.to_owned());
    }
    assert_eq!(parsed.len(), 12);
}
