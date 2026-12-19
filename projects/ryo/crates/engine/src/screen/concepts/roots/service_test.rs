//! Tests for crossing domain-step extraction.
use super::interface::RootsServicePort;

use crate::screen::concepts::compile::constants::{DOMAIN_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::{RootCertificate, RootIndex};
use instrumentation::Off;

#[test]
fn certificates_are_unique_and_ordered_by_root() {
    check(&super::factory::new(Off));
}
fn check(service: &impl RootsServicePort) {
    let certificate = |root| RootCertificate {
        root: RootIndex(root),
        nodes: DOMAIN_ANY,
        guard: NEED_EMPTY,
        facts: Box::new([]),
        columns: Box::new([]),
        location_columns: Some(Box::new([])),
        distinct: ryo_tree::tree_read::types::Presence::Absent,
    };
    let mut certificates = vec![certificate(1), certificate(0), certificate(1)];
    let expected = vec![certificate(0), certificate(1)];
    assert_ne!(certificates, expected);
    service.finalize(&mut certificates);
    assert_eq!(certificates, expected);
}
