//! Project inputs are selected once, worker inputs are independent per reader.
use super::interface::WalkDependenciesServicePort;
use crate::author::types::ProjectDependencies;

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
    let selected = service.into_worker();
    assert_eq!((selected.worker)(selected.instruments), 11);
    assert_eq!(projects.get(), 1);
}
