//! The `notes` port's fake runs the port's contract.

use super::NotesFake;

#[test]
fn succeeds() {
    crate::outbound::notes::fixtures::contract::check(&NotesFake);
}
