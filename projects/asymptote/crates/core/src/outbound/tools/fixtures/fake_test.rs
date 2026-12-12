//! The `tools` port's fake runs the port's contract.

use super::super::contract::check;
use super::ToolsFake;
use crate::outbound::tools::types::{Captured, Completion, Ending};
use asymptote_values::domain::manifest::types::{Argument, ProductRoot};

#[test]
fn succeeds() {
    let mut fake = ToolsFake::default()
        .answering("echo", 0, "out\n")
        .answering("false", 1, "");
    let _inserted = fake.answers.insert(
        Argument("sleep".into()),
        Completion {
            ending: Ending::TimedOut,
            stdout: Captured::default(),
            stderr: Captured::default(),
        },
    );
    check(&fake, &ProductRoot("/fake".into()));
}
