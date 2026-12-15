//! Public bind behavior.
use crate::fixtures;
#[test]
fn publishes_only_accepted_bindings() {
    let loaded = fixtures::load(&fixtures::loader(instrumentation::Off));
    let bound = fixtures::bind(&fixtures::binder(instrumentation::Off), &loaded.programs);
    assert_eq!(
        ryo_programs::bindings(&bound, 0_u32.into()),
        &[ryo_plan::lower::types::BindingNumber(0.into())]
    );
    assert_eq!(ryo_programs::bindings(&bound, 1_u32.into()).len(), 0);
}
