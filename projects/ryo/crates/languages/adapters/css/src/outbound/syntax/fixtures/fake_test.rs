//! The `syntax` port's fake runs the port's contract.

use super::super::contract::check;
use super::SyntaxFake;

#[test]
fn succeeds() {
    let view = crate::fixtures::contracts::view(
        crate::fixtures::contract::QuietKit,
        ryo_language::testing::dictionaries::factory::new(crate::fixtures::contract::QuietKit),
    );
    check(&SyntaxFake::new(view));
}
