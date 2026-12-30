//! End-to-end tests for stateless direct-pull matching (`direct_match`).

use self::harness::fixtures::{self as harness_fixtures, DirectTestError, QuietKit};
use super::concepts::compiler;
use super::concepts::compiler::interface::CompilerServicePort as _;
use super::interface::DirectMatchServicePort as _;
use crate::direct_walk::schema::WalkAction;
use ryo_language::{NameText, SyntaxAcceptance};

mod axes;
mod boundaries;
mod boundaries_compiler;
mod bounded_work;
mod capabilities;
mod compile_guards;
mod differential_oracle;
mod directives;
mod equivalence_semantics;
mod equivalence_semantics_edges;
mod equivalence_structural;
mod harness;
mod joins;
mod keyed_descendant;
mod lexical_walk;
mod lifecycle_depth;
mod operators;
mod profile_diagnostics;
mod round4;
mod round4_dispatch;
mod round5;
mod round5_short_circuit;
mod round6;
mod screening;
mod semantic_binding_root;
mod streaming_flush;
mod tier3_fast_gate_and_root_cache;
mod wave_b;
mod wave_c_aggregates;
mod wave_c_spatial;

#[test]
fn enter_directory_descends_when_program_has_no_directory_prefix_gate()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], harness_fixtures::test_caps(), &[])?;
    let provider = harness_fixtures::sample_provider(SyntaxAcceptance::Accepted);
    let exec = harness_fixtures::make_exec(&provider);
    let action = exec.enter_directory(&program, NameText::from("src"))?;
    assert_eq!(action, WalkAction::Descend);
    Ok(())
}
