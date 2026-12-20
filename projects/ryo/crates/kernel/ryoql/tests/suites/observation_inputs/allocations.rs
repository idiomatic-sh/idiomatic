//! Exercise observation inputs on a checked query fixture.
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_operators::prepare::types::StepScope;
use ryo_ryoql::check::types::BoundObservationInput;
use ryo_ryoql::observation_inputs::interface::ObservationInputsServicePort as _;
use ryo_ryoql::observation_inputs::types::SeenObservationBindings;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_ryoql::observation_inputs::factory::new(Off);
    let input = BoundObservationInput {
        name: "external".to_owned().into(),
        columns: vec![],
        scope: StepScope::PerFile,
    };
    let mut seen = SeenObservationBindings::default();
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _answer = std::hint::black_box({
            service
                .validate_local_input(&mut seen, &[], &[], &input)
                .expect("unique");
            seen.0.len()
        });
    }
    drop(seen);
    let after = HeapStats::get();
    let allocated = after.total_blocks - before.total_blocks;
    assert!(allocated <= 1, "allocated {allocated} blocks");
    assert!(after.curr_bytes <= before.curr_bytes);
}
