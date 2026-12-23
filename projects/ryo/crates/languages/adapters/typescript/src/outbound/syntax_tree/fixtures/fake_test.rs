//! Prove that the fake behaves like a real adapter.
use super::SyntaxTreeFake;

#[test]
fn passes_contract() {
    super::super::contract::check(&SyntaxTreeFake);
}
