//! Replay runner for `idiomatic-sh-ryo-binding-starlark-runtime`.

use application::eval::EvalReplay;
use domain::dsl::DslReplay;
use domain::schedule::ScheduleReplay;
use domain::validation::ValidationReplay;
use inbound::use_cases::load::LoadReplay;
use outbound::vm::VmReplay;
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::path::Path;

mod application;
mod domain;
mod inbound;
mod outbound;

fn main() -> Result<(), ReplayError> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/load/small");
    let manifest = Capture::manifest(&dir);
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_with::<LoadReplay, _>(&manifest, |kit| {
        ryo_binding_starlark_runtime::factory::new(kit.at_point(
            "ryo_binding_starlark_runtime::inbound::use_cases::load::use_case::LoadUseCaseImpl.load",
        ))
    })?;
    suite.run_with::<EvalReplay, _>(&manifest, |kit| {
        ryo_binding_starlark_runtime::factory::new(
            kit.at_point(
                "ryo_binding_starlark_runtime::application::eval::service::EvalService.eval",
            ),
        )
    })?;
    suite.run_with::<ScheduleReplay, _>(&manifest, |kit| {
        ryo_binding_starlark_runtime::factory::new(kit.at_point(
            "ryo_binding_starlark_runtime::domain::schedule::service::ScheduleService.plan_batch",
        ))
    })?;
    suite.run_with::<DslReplay, _>(&manifest, |kit| {
        ryo_binding_starlark_runtime::factory::new(
            kit.at_point("ryo_binding_starlark_runtime::domain::dsl::service::DslService.globals"),
        )
    })?;
    suite.run_with::<ValidationReplay, _>(&manifest, |kit| {
        ryo_binding_starlark_runtime::factory::new(kit.at_point(
            "ryo_binding_starlark_runtime::domain::validation::service::ValidationService.validate",
        ))
    })?;
    suite.run_with::<VmReplay, _>(&manifest, |kit| {
        ryo_binding_starlark_runtime::factory::new(kit.at_point(
            "ryo_binding_starlark_runtime::outbound::vm::adapters::starlark_rust::adapter::VmStarlarkRustAdapter.evaluate_batch",
        ))
    })?;
    suite.finish()
}
