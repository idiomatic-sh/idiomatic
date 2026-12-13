//! The `syntax` port's fake runs the port's contract.

use super::super::contract::check;
use super::SyntaxFake;

#[test]
fn succeeds() {
    let view = crate::domain::file_view::service::FileViewService::new(
        ryo_language::CellsService,
        crate::fixtures::contract::QuietKit,
    );
    check(&SyntaxFake(
        view,
        crate::SyntaxService::new(crate::fixtures::contract::QuietKit),
    ));
}
