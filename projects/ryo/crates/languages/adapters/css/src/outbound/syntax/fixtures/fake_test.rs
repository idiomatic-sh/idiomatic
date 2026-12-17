//! The `syntax` port's fake runs the port's contract.

use super::SyntaxFake;
use crate::fixtures::contract::QuietKit;

#[test]
fn succeeds() {
    let view =
        crate::fixtures::contracts::view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit));
    crate::outbound::syntax::fixtures::contract::check(&SyntaxFake::new(view));
}
