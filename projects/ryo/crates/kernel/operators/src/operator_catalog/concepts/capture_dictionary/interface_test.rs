//! The borrowed recorder must be the one installed by the caller.
use super::interface::CaptureDictionaryServicePort as _;
use crate::run::service_test::Calls;
use instrumentation::{Instruments as _, recording::Recorder};
#[test]
fn worker_keeps_its_selected_recorder() {
    const POINT: &str = concat!(module_path!(), "::probe");
    let kit = Recorder::default();
    let worker = super::factory::new(
        kit.clone(),
        crate::operator_catalog::concepts::capture_walk::factory::new(kit.clone()),
    );
    assert_eq!(worker.observer(), &Calls(POINT, 0));
    worker.observer().measure(POINT.into(), || ());
    assert_eq!(&kit, &Calls(POINT, 1));
}
