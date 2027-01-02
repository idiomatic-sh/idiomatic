//! Behavioral unit proofs for `LoadUseCaseImpl` wired over `ValidationService`, `EvalService`, and `VmFake`.

use super::errors::LoadError;
use super::fixtures::contract::{self, CASES};
use super::types::{PackReport, PackRequest};
use crate::cases::{self, Word};
use crate::outbound::vm::fixtures::fake::VmFake;
use instrumentation::Off;

fn subject(request: PackRequest) -> Result<PackReport, LoadError> {
    let validator = crate::domain::validation::factory::new(Off);
    let schedule = crate::domain::schedule::factory::new(Off);
    let dsl = crate::domain::dsl::factory::new(Off);
    let eval = crate::application::eval::factory::new(schedule, dsl, VmFake, Off);
    let operation = super::factory::new(validator, eval, Off);
    contract::check(&operation, request)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}
