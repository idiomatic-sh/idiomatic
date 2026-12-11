//! The `junit` port's failures.

/// Why a tool's output could not be read as a `JUnit` report.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum JunitError {
    /// It is not a `JUnit` report: no output, malformed markup, or no testsuite root element.
    #[error("the output is not a JUnit report: {reason}")]
    Unparsable {
        /// What the parser said.
        reason: String,
    },
}
