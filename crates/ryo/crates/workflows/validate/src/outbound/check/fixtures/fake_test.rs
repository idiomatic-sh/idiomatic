//! The `check` port's fake runs the port's contract.

use super::super::contract::check;
use super::CheckFake;

#[test]
fn passes_contract() {
    check(&CheckFake::contract());
}
