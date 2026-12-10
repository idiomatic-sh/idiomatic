//! Retained parsed values can cross workers without cloning the fragment map.
#[test]
fn retained_parses_can_be_shared_across_workers() {
    fn requires_shared<T>()
    where
        T: Send + Sync,
    {
    }
    requires_shared::<crate::SharedProgram>();
    requires_shared::<crate::ParsedModules>();
}

#[test]
fn cloned_catalog_lends_the_same_immutable_fragments() {
    use crate::Parse as _;
    use crate::cases::{FRAGMENT, catalog, parser};
    use crate::parse::service::{ParseService, fragments};
    let parsed = ParseService::new(parser(), instrumentation::Off)
        .modules(&catalog(&[("fragment", FRAGMENT)]))
        .expect("fragment");
    assert!(std::ptr::eq(fragments(&parsed), fragments(&parsed.clone())));
    assert_eq!(fragments(&parsed).len(), 1);
}
