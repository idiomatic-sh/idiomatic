//! Reject invalid targets before lookup.
use super::schema::ResolvedImport;
use crate::linking::types::ImportSource;
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryView;
#[test]
fn distinguish_blank_and_named_targets() {
    let root = QuerySourceId::from(QueryView::from("root"));

    let resolve = |name: &str| {
        let import = ImportDeclaration {
            alias: "x".to_owned().into(),
            module: name.to_owned().into(),
            span: crate::cases::span(0, 2),
        };
        ResolvedImport::try_from(ImportSource {
            source: &root,
            import: &import,
        })
        .map(|target| target.0.to_string())
    };
    assert_eq!(resolve("module").expect("named target"), "module");
    assert_eq!(
        resolve(" ").expect_err("blank target").to_string(),
        "invalid module id: query source id is blank"
    );
}
