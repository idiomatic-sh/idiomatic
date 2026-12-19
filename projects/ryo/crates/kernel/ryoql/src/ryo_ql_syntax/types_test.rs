//! Shared identities identify catalogs deterministically by their ordered module contents.
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::QueryView;
use crate::ryo_ql_syntax::errors::QueryBundleError;
use crate::ryo_ql_syntax::schema::CatalogContent;
use crate::ryo_ql_syntax::schema::CatalogIdentity;
use crate::ryo_ql_syntax::schema::CatalogSources;
use crate::ryo_ql_syntax::schema::QueryBundle;
use crate::ryo_ql_syntax::schema::QueryModuleCatalog;
use crate::ryo_ql_syntax::schema::QueryModuleSource;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use crate::ryo_ql_syntax::types::QueryModuleText;
use std::collections::HashMap;

#[test]
fn source_and_module_catalog_preserve_bytes_order_and_identity() {
    let make = |text: &str| {
        QueryModuleCatalog::try_from(Vec::from(["beta", "alpha"].map(|name| {
            QueryModuleSource::try_from(QueryModuleText {
                id: name.into(),
                text: text.into(),
            })
            .expect("nonblank identity")
        })))
        .expect("different names")
    };
    let catalog = make(" some text ");
    let equal = make(" some text ");
    let different = make(" other text ");
    assert_eq!(catalog, equal);
    assert_ne!(catalog, different);
    assert_eq!(CatalogContent::from(&catalog), CatalogContent::Modules);
    assert_eq!(
        CatalogContent::from(&QueryModuleCatalog::try_from(Vec::from([])).expect("empty")),
        CatalogContent::Empty
    );
    let keys = HashMap::from([(CatalogIdentity::from(&catalog), 1_u8)]);
    assert_eq!(
        keys.get(&CatalogIdentity::from(&catalog.clone())),
        Some(&1_u8)
    );
    assert_eq!(keys.get(&CatalogIdentity::from(&equal)), Some(&1_u8));
    assert_eq!(keys.get(&CatalogIdentity::from(&different)), None);
    let docs = CatalogSources::from(&catalog)
        .map(|source| {
            (
                source.id.to_string(),
                source.name.to_string(),
                <&str>::from(source.text),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        docs,
        [
            ("alpha".to_owned(), "alpha".to_owned(), " some text "),
            ("beta".to_owned(), "beta".to_owned(), " some text ")
        ]
    );
    let root_doc = RyoQlQuery::try_from(QueryBundle {
        id: "root".into(),
        text: " literal ".into(),
        catalog: &catalog,
    })
    .expect("distinct, present root");
    assert_eq!(<&str>::from(QueryView::from(&root_doc)), " literal ");
    assert_eq!(
        <&str>::from(QueryView::from(
            (<&QuerySourceId>::from(&root_doc)).as_ref()
        )),
        "root"
    );
    let doc = || {
        QueryModuleSource::try_from(QueryModuleText {
            id: "alpha".into(),
            text: "".into(),
        })
        .expect("empty module text is valid at collection")
    };
    assert_eq!(
        QueryModuleCatalog::try_from(Vec::from([doc(), doc()])).expect_err("duplicate documents"),
        QueryBundleError::DuplicateSourceId {
            id: QuerySourceId::from(QueryView::from("alpha"))
        }
    );
    assert_eq!(
        AsRef::<[QueryTraceSite]>::as_ref(&QueryTrace::from(Vec::new())),
        &[]
    );
}

#[test]
fn cloned_traces_share_the_ordered_import_and_call_sites() {
    let site = |source: &str, target: &str, start, end| QueryTraceSite {
        source_id: QueryView::from(source).into(),
        target_id: QueryView::from(target).into(),
        span: crate::cases::span(start, end),
    };
    let expected = [site("root", "first", 3, 8), site("first", "child", 12, 19)];
    let trace = QueryTrace::from(expected.to_vec());
    let cloned = trace.clone();
    assert_eq!(AsRef::<[QueryTraceSite]>::as_ref(&cloned), expected);
    assert!(std::ptr::eq(
        AsRef::<[QueryTraceSite]>::as_ref(&trace),
        AsRef::<[QueryTraceSite]>::as_ref(&cloned)
    ));
}
