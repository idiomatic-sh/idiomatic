//! Cucumber acceptance step definitions for `load`.

use super::Behavior;
use crate::runtime;
use instrumentation::Off;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::interface::BindingServicePort as _;

/// Load a valid Starlark query pack through the public crate factory.
#[cucumber::when("a valid Starlark query pack is loaded")]
fn load_valid_pack(world: &mut Behavior) {
    let loader = ryo_binding_starlark_runtime::factory::new(Off);
    world.verdict = Some(loader.load(runtime::valid_request()).map(|rules| {
        rules
            .0
            .into_iter()
            .map(|rule| String::from(rule.id.0.as_ref()))
            .collect()
    }));
}

/// Load an empty Starlark request through the public crate factory.
#[cucumber::when("an empty Starlark load request is loaded")]
fn load_empty_pack(world: &mut Behavior) {
    let loader = ryo_binding_starlark_runtime::factory::new(Off);
    world.verdict = Some(loader.load(runtime::empty_request()).map(|rules| {
        rules
            .0
            .into_iter()
            .map(|rule| String::from(rule.id.0.as_ref()))
            .collect()
    }));
}

/// Verify the loaded rule list contains the expected rule identifier.
#[cucumber::then("loading returns the compiled query rule")]
fn assert_loaded_rule(world: &mut Behavior) {
    assert_eq!(
        world.verdict,
        Some(Ok(vec![String::from("bdd/no-eval")])),
        "compiled rule id must match request"
    );
}

/// Verify that an empty request is refused with `BindingError::EmptyEntries`.
#[cucumber::then("loading refuses the empty request")]
fn assert_empty_refusal(world: &mut Behavior) {
    assert_eq!(
        world.verdict,
        Some(Err(BindingError::EmptyEntries)),
        "empty load request must be refused with EmptyEntries"
    );
}
