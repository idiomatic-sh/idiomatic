//! Tests for witness algebra types and constants.

use super::types::{DomainId, FactAvailability, NeedId, Polarity, ScreenDomain, ScreenNeed};
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY};

#[test]
fn canonical_domain_and_need_indices_are_distinct() {
    assert_eq!(
        DOMAIN_ANY,
        DomainId(0_usize),
        "DOMAIN_ANY must occupy slot 0"
    );
    assert_eq!(
        DOMAIN_EMPTY,
        DomainId(1_usize),
        "DOMAIN_EMPTY must occupy slot 1"
    );
    assert_eq!(NEED_ANY, NeedId(0_usize), "NEED_ANY must occupy slot 0");
    assert_eq!(NEED_EMPTY, NeedId(1_usize), "NEED_EMPTY must occupy slot 1");
    assert_ne!(
        ScreenDomain::Any,
        ScreenDomain::Empty,
        "Any and Empty domains must differ"
    );
    assert_ne!(
        ScreenNeed::Any,
        ScreenNeed::Empty,
        "Any and Empty needs must differ"
    );
    assert_ne!(
        FactAvailability::Available,
        FactAvailability::Unavailable,
        "Available and Unavailable fact availability must differ"
    );
    assert_eq!(
        format!("{:?}", Polarity::Positive),
        "Positive",
        "positive polarity Debug format must be stable"
    );
}
