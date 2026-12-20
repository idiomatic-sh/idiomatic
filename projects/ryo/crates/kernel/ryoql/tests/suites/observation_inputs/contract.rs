//! Exercise observation inputs on a checked query fixture.
use instrumentation::Off;
use ryo_operators::prepare::types::StepScope;
use ryo_ryoql::check::types::BoundObservationInput;
use ryo_ryoql::observation_inputs::interface::ObservationInputsServicePort as _;
use ryo_ryoql::observation_inputs::types::SeenObservationBindings;

#[test]
fn public_contract() {
    let service = ryo_ryoql::observation_inputs::factory::new(Off);
    let input = BoundObservationInput {
        name: "external".to_owned().into(),
        columns: vec![],
        scope: StepScope::PerFile,
    };
    let mut seen = SeenObservationBindings::default();
    let answer = {
        service
            .validate_local_input(&mut seen, &[], &[], &input)
            .expect("unique");
        seen.0.len()
    };
    assert_eq!(answer, 1);
}
