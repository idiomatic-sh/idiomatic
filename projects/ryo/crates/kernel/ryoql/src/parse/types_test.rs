//! Retained parsed values can cross workers without cloning the fragment map.
use crate::cases_test as cases;
use crate::cases_test::FRAGMENT;
use crate::parse::interface::ParseServicePort as _;
use crate::parse::types::ParsedModules;
use crate::parse::types::SharedProgram;
use instrumentation::Off;

#[test]
fn retained_parses_can_be_shared_across_workers() {
    fn requires_shared<T>()
    where
        T: Send + Sync,
    {
    }
    requires_shared::<SharedProgram>();
    requires_shared::<ParsedModules>();
}

#[test]
fn cloned_catalog_lends_the_same_immutable_fragments() {
    let parsed = crate::factory::new(cases::parser(), Off)
        .modules(&cases::catalog(&[("fragment", FRAGMENT)]))
        .expect("fragment");
    assert!(std::ptr::eq(parsed.as_ref(), parsed.clone().as_ref()));
    assert_eq!(parsed.as_ref().0.len(), 1);
}
