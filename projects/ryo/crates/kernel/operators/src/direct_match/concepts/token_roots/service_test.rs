//! Unit proofs for `TokenRootsService`.

use super::factory;
use super::interface::TokenRootsServicePort;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::schema::SourceBytes;
use instrumentation::Off;
use ryo_language::Flag;

fn check(subject: impl TokenRootsServicePort) {
    let comp = compiler::factory::new(Off);
    let program = comp.compile(&[], &[]).expect("empty program compiles");
    let view = ActiveScreenView {
        admitted: &[],
        admitted_bits: &[],
        active_token_roots: &[],
        kind_flags: &[],
        trie_live: &[],
    };
    assert_eq!(
        subject.subtree_may_match(&program, view, SourceBytes(b"fn x() {}")),
        Flag::Lowered
    );
}

#[test]
fn token_roots_skips_when_no_active_clauses() {
    check(factory::new(Off));
}
