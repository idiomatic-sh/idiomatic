//! The `judge` port's fake runs the port's contract.

use super::super::contract::check;
use super::JudgeFake;

#[test]
fn passes_contract() {
    check(&JudgeFake::contract());
}
