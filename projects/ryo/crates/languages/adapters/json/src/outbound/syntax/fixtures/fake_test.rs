//! The `syntax` port's fake runs the port's contract.

use super::super::contract::check;
use super::FakeFactory;

#[test]
fn succeeds() {
    check(&FakeFactory);
}
