//! Shared identities identify catalogs deterministically by their ordered module contents.
use super::service;
use super::service::{content, query_source_id_text, root, root_id, sites};
use crate::{
    CatalogContent, QueryBundleError, QuerySourceId, QueryTrace, QueryTraceSite, QueryView,
};
use std::collections::HashMap;

#[test]
fn source_and_module_catalog_preserve_bytes_order_and_identity() {
    let make = |text: &str| {
        service::query_module_catalog_try_new(["beta", "alpha"].map(|name| {
            service::query_module_source_try_new(name.into(), text.into())
                .expect("nonblank identity")
        }))
        .expect("different names")
    };
    let catalog = make(" some text ");
    let equal = make(" some text ");
    let different = make(" other text ");
    assert_eq!(catalog, equal);
    assert_ne!(catalog, different);
    assert_eq!(content(&catalog), CatalogContent::Modules);
    assert_eq!(
        content(&service::query_module_catalog_try_new([]).expect("empty")),
        CatalogContent::Empty
    );
    let keys = HashMap::from([(service::identity(&catalog), 1_u8)]);
    assert_eq!(keys.get(&service::identity(&catalog.clone())), Some(&1_u8));
    assert_eq!(keys.get(&service::identity(&equal)), Some(&1_u8));
    assert_eq!(keys.get(&service::identity(&different)), None);
    let docs = service::sources(&catalog)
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
    let root_doc = service::with_modules("root".into(), " literal ".into(), &catalog)
        .expect("distinct, present root");
    assert_eq!(<&str>::from(root(&root_doc)), " literal ");
    assert_eq!(
        <&str>::from(query_source_id_text(root_id(&root_doc))),
        "root"
    );
    let doc = || {
        service::query_module_source_try_new("alpha".into(), "".into())
            .expect("empty module text is valid at collection")
    };
    assert_eq!(
        service::query_module_catalog_try_new([doc(), doc()]).expect_err("duplicate documents"),
        QueryBundleError::DuplicateSourceId {
            id: QuerySourceId::from(QueryView::from("alpha"))
        }
    );
    assert_eq!(sites(&QueryTrace::from(Vec::new())), &[]);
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
    assert_eq!(sites(&cloned), expected);
    assert!(std::ptr::eq(sites(&trace), sites(&cloned)));
}
