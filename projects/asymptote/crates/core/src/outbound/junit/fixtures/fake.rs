//! The fake of the `junit` port: the test failures each text stands for, given up front.

use std::collections::BTreeMap;

use crate::outbound::junit::errors::JunitError;
use crate::outbound::junit::interface::JunitPort;
use crate::outbound::junit::types::{JunitText, TestFailures};
use asymptote_values::domain::judgement::types::{
    Tail, TestClass, TestFailure, TestLocation, TestName, TestOutcome,
};
use asymptote_values::domain::violations::types::{LineNumber, MessageText, RepoPath};

/// What the core's tests stand in for `junit` with.
#[derive(Debug, Default)]
pub struct JunitFake {
    /// What each text reads as, by the text itself.
    texts: BTreeMap<Box<str>, TestFailures>,
}

impl JunitPort for JunitFake {
    fn read(&self, text: &JunitText) -> Result<TestFailures, JunitError> {
        self.texts
            .get(&text.0)
            .cloned()
            .ok_or_else(|| JunitError::Unparsable {
                reason: "the fake holds no such text".to_owned(),
            })
    }
}

/// A fake whose text `said` reads as `failures`.
#[must_use]
pub fn reading(said: &str, failures: Vec<TestFailure>) -> JunitFake {
    JunitFake {
        texts: BTreeMap::from([(said.into(), TestFailures(failures))]),
    }
}

/// A failing test case with a source file and line.
#[must_use]
pub fn failure(classname: &str, name: &str, file: &str, line: u32, message: &str) -> TestFailure {
    TestFailure {
        classname: TestClass(classname.into()),
        name: TestName(name.into()),
        location: TestLocation::Line(RepoPath(file.into()), LineNumber(line)),
        outcome: TestOutcome::Failure,
        message: MessageText(message.into()),
        detail: Tail::default(),
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
