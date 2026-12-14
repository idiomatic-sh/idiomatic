//! The `syntax` port's fake runs the port's contract.

use super::super::contract::check;
use super::SyntaxFake;

#[test]
fn succeeds() {
    use ryo_language::TreeText as _;
    let fake = SyntaxFake::new();
    check(&fake);
    let tree = super::super::contract::tree_of(&fake, b"bad");
    assert_eq!(
        tree.acceptance_of(),
        ryo_language::SyntaxAcceptance::Rejected
    );
    assert_eq!(usize::from(tree.syntax_error_count()), 1);
}
