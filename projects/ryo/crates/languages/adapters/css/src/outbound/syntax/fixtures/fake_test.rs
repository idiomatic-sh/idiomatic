//! The `syntax` port's fake runs the port's contract.

use super::super::contract::check;
use super::SyntaxFake;

#[test]
fn succeeds() {
    let view = crate::domain::file_view::factory::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::CellsService,
    );
    check(&SyntaxFake(view));
}
