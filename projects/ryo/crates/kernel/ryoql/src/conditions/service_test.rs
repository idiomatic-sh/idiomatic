//! A kind is attributable only when exactly one comparison names it.
use crate::{
    Attribution, Check as _,
    cases::{catalog, checker, request},
};
use instrumentation::Off;
#[test]
fn root_locations_require_exactly_one_matching_comparison() {
    let check = checker(Off);
    for (where_clause, found) in [
        ("kind=\"node\"", true),
        ("kind=\"other\"", false),
        ("kind=\"node\" and kind=\"node\"", false),
    ] {
        let root = format!(
            "let hits=select * from \"function\" where {where_clause}; emit hits subject file key(file);"
        );
        let query = check
            .check(request(&root, &catalog(&[])))
            .expect("valid root");
        assert_eq!(
            super::service::located(&query.linked, "node".into()),
            check.locate(&query, "node".into())
        );
        match check.locate(&query, "node".into()) {
            Attribution::Located(origin) => {
                assert!(found);
                assert_eq!(origin.source_id.to_string(), "<query>");
                assert_eq!(
                    root.get(usize::from(origin.span.start)..usize::from(origin.span.end))
                        .expect("parser returned valid UTF-8 source boundaries")
                        .trim_end(),
                    "kind=\"node\""
                );
            }
            Attribution::Unlocated => assert!(!found),
        }
    }
}
