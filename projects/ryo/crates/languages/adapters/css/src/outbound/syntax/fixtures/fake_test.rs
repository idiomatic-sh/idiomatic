//! The `syntax` port's fake runs the port's contract.

use super::SyntaxFake;
use crate::fixtures::contract::QuietKit;

#[test]
fn succeeds() {
    let view = crate::fixtures::contracts::view(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    crate::outbound::syntax::fixtures::contract::check(&SyntaxFake::new(view));
}
