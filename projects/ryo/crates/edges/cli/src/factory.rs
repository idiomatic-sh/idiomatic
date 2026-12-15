//! Bind startup settings and the language and presentation factories for this executable.

use crate::resources;
use ryo_language::ProjectInputsServicePort as _;

/// Construct a reusable runner with the process directory, worker budget and caller’s recorder.
/// Parsing happens before language connection, so help and usage errors need no project services.
#[must_use = "run a command with the constructed runner"]
pub fn new<I>(
    here: ryo_language::RootPath,
    machine: ryo_query::WorkerCount,
    kit: I,
) -> impl resources::CliRunnerServicePort
where
    I: instrumentation::Instruments,
{
    let registry = crate::languages::LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    );
    resources::factory::new(
        kit,
        here,
        machine,
        move || registry.clone().connect(),
        crate::output::render::factory::render,
    )
}
