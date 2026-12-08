//! Whole-document refusals and fragment source ranges.
use crate::{Syntax as _, SyntaxError, cases::parser};
use winnow::Parser as _;
const FRAGMENT_DOCUMENT: &str = "import nested from \"shared/predicate\";\ninput candidates: relation<id: node, file: file, span: span, line: number>;\nparam inline-pattern: string;\nparam range-pattern: string;\noutput relation<id: node, file: file, span: span>;\nlet violations = select id, file, span from candidates;\nreturn violations;";
const MISSPELLED: &str = "let a = selekt * from \"x\"; emit a subject path key(path);";
const TWO_EMITS: &str =
    "let a = select * from \"x\"; emit a subject path key(path); emit a subject path key(path);";
const UNCLOSED: &str = "let a = select * from \"syntax-tree\" where (kind = \"a\" or kind = \"b\";\nemit a subject \"file\" key(\"span\");";
const DANGLING_OR: &str = "let a = select * from \"syntax-tree\" where kind = \"a\" or;\nemit a subject \"file\" key(\"span\");";
#[test]
fn fragment_emit_is_rejected_at_its_original_module_span() {
    let fragment=crate::syntax::service::query_module_source_try_new("fragment".into(),"output relation<id: node>;\nlet rows = select id from \"syntax-tree\";\nreturn rows;\nemit rows subject id key(id);".into()).unwrap();
    let modules = crate::syntax::service::query_module_catalog_try_new([fragment]).unwrap();
    let bundle = crate::syntax::service::with_modules(
        "root".into(),
        "let rows = select id from \"syntax-tree\"; emit rows subject id key(id);".into(),
        &modules,
    )
    .unwrap();
    let error = parser()
        .read_bundle(&bundle)
        .expect_err("fragment modules have return, not emit");
    assert!(
        matches!(error, SyntaxError::Located { origin, .. } if <&str>::from(crate::syntax::service::query_source_id_text(&origin.source_id)) == "fragment" && usize::from(origin.span.start) > 0)
    );
}
#[test]
fn a_misspelled_keyword_is_unreadable() {
    assert!(matches!(
        parser().read(MISSPELLED.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn a_second_emit_line_is_unreadable() {
    assert!(matches!(
        parser().read(TWO_EMITS.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn an_unclosed_parenthesis_is_unreadable() {
    assert!(matches!(
        parser().read(UNCLOSED.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn an_or_with_nothing_after_it_is_unreadable() {
    assert!(matches!(
        parser().read(DANGLING_OR.into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn fragment_document_reads_typed_signature_nested_import_and_return() {
    use winnow::stream::LocatingSlice;

    let parsed = crate::program_text::service::fragment_program
        .parse(LocatingSlice::new(FRAGMENT_DOCUMENT))
        .expect("fragment has a signature and result");
    assert_eq!(parsed.imports.len(), 1);
    assert_eq!(
        crate::program::service::spelling(&parsed.imports[0].alias),
        "nested"
    );
    assert_eq!(
        crate::program::service::spelling(&parsed.imports[0].module),
        "shared/predicate"
    );
    assert_eq!(parsed.inputs.len(), 1);
    assert_eq!(parsed.inputs[0].relation.columns.len(), 4);
    assert_eq!(parsed.parameters.len(), 2);
    assert_eq!(parsed.output.columns.len(), 3);
    assert_eq!(
        crate::program::service::spelling(&parsed.result.step.0),
        "violations"
    );

    let root = parser()
        .read(include_str!("../../tests/fixtures/check/django/rule.ryoql").into())
        .expect("the captured LOG009 import parses alongside its query statements");
    let expected_module = include_str!("../../tests/fixtures/check/django/fragments.list")
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .find(|(_, path)| *path == "fragments/suppress-matches.ryoql")
        .expect("the independently captured module is present")
        .0;
    assert_eq!(root.imports.len(), 1);
    assert_eq!(
        crate::program::service::spelling(&root.imports[0].alias),
        "observation_matches"
    );
    assert_eq!(
        crate::program::service::spelling(&root.imports[0].module),
        expected_module
    );
}
