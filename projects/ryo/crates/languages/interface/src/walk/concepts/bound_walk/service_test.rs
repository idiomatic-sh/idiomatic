//! Constructors are retained while worker roles are refreshed per reader.
use super::interface::BoundWalkServicePort;
use super::types::WalkParts;
use instrumentation::Off;
use std::sync::atomic::{AtomicU32, Ordering};
#[test]
fn worker_inputs_are_fresh() {
    let next = AtomicU32::new(11);
    check(&super::factory::new(
        Off,
        move |_| next.fetch_add(1, Ordering::Relaxed),
        93_u32,
    ));
}
/// A second reader gets another worker without replacing the selected constructors.
fn check(service: &impl BoundWalkServicePort<Roles = u32, Constructors = u32>) {
    let first = WalkParts {
        roles: 11,
        constructors: 93,
    };
    let second = WalkParts {
        roles: 12,
        constructors: 93,
    };
    assert_eq!(service.parts(), first);
    assert_eq!(service.parts(), second);
}
