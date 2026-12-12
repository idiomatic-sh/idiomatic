//! The types of the `junit` port: plain data, public fields and derives, with no constructor and no inherent impl.

use asymptote_values::domain::judgement::types::TestFailure;

/// A tool's `JUnit` report output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JunitText(pub Box<str>);

/// The failing and erroring test cases read from a `JUnit` report; empty when every test passed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestFailures(pub Vec<TestFailure>);
