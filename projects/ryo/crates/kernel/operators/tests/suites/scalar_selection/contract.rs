//! Every built-in predicate and writer keeps its public identity.
use crate::recorder::SCALARS;
use instrumentation::Off;
use ryo_operators::scalar_selection::factory;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;

#[test]
fn native_selection_preserves_the_complete_scalar_vocabulary() {
    let selected = factory::new(Off);
    check(&selected);
    check(&selected.clone());
}

fn check(selection: &impl ScalarSelectionServicePort) {
    for (function, spelling, _) in SCALARS {
        assert_eq!(selection.select(function), function, "{spelling}");
    }
}
