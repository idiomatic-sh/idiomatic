//! Project inputs are selected once, worker inputs are independent per reader.
use super::interface::WalkDependenciesServicePort;
use crate::author::types::ProjectDependencies;
use crate::walk::concepts::bound_walk::interface::BoundWalkServicePort;
use crate::walk::concepts::bound_walk::types::WalkParts;
use instrumentation::Off;
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

/// Independent project and worker observations through both typed contracts.
fn check(
    service: &impl WalkDependenciesServicePort<Off, Project: Fn() -> ProjectDependencies<u32, u32>>,
) {
    let expected = ProjectDependencies {
        files: 7,
        context: 41,
    };
    assert_eq!(service.project(), expected);
}

/// Bind retained constructor identity to a fresh reader supply.
fn bind<D>(service: D) -> impl BoundWalkServicePort<Roles = u32, Constructors = u32>
where
    D: WalkDependenciesServicePort<Off>,
    D::Worker: Fn(Off) -> u32 + Send + Sync + 'static,
{
    D::Bound::from((service, 93_u32))
}

/// A second reader gets another worker without replacing the selected constructors.
fn check_worker(service: &impl BoundWalkServicePort<Roles = u32, Constructors = u32>) {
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

#[test]
fn reader_bindings_preserve_the_selected_roles() {
    let projects = Cell::new(0_u32);
    let next = AtomicU32::new(11);
    let service = super::factory::new(
        Off,
        || {
            projects.set(projects.get() + 1);
            ProjectDependencies {
                files: 7_u32,
                context: 41_u32,
            }
        },
        move |_| next.fetch_add(1, Ordering::Relaxed),
    );
    assert_eq!(projects.get(), 0);
    check(&service);
    check_worker(&bind(service));
    assert_eq!(projects.get(), 1);
}
