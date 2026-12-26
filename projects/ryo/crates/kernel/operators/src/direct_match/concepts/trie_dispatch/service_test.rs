//! Unit proofs for `TrieDispatchService`.

use super::factory;
use super::interface::TrieDispatchServicePort;
use instrumentation::Off;
use ryo_language::Count;

fn check(mut subject: impl TrieDispatchServicePort) {
    subject.reset_file(Count(0));
}

#[test]
fn trie_dispatch_resets_generation_state() {
    check(factory::new(Off));
}
