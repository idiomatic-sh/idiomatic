//! The `junit` port's fake answers what it was given, and refuses what it was not.

use super::{JunitFake, failure, reading};
use crate::outbound::junit::errors::JunitError;
use crate::outbound::junit::interface::JunitPort as _;
use crate::outbound::junit::types::JunitText;

#[test]
fn succeeds() {
    let fake = reading(
        "xml",
        vec![failure("suite", "test_one", "tests/a.rs", 12, "boom")],
    );
    assert_eq!(
        fake.read(&JunitText("xml".into())).map(|read| read.0.len()),
        Ok(1)
    );
}

#[test]
fn refuses() {
    assert!(
        matches!(
            JunitFake::default().read(&JunitText(Box::default())),
            Err(JunitError::Unparsable { .. })
        ),
        "a text the fake was not given is unparsable"
    );
}
