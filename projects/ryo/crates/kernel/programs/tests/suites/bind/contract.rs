//! Public bind behavior.
use crate::fixtures;
use instrumentation::Off;
use ryo_programs::bind::types::BoundBindingsView;

#[test]
fn publishes_only_accepted_bindings() {
    let loaded = fixtures::load(&fixtures::loader(Off));
    let bound = fixtures::bind(&fixtures::binder(Off), &loaded.programs);
    assert_eq!(
        BoundBindingsView::from((&bound, 0_u32.into())).0,
        &[ryo_plan::lower::types::BindingNumber(0.into())]
    );
    assert_eq!(BoundBindingsView::from((&bound, 1_u32.into())).0.len(), 0);
}
