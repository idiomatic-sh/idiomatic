//! What the `junit` port asks of the outside, in the core's own vocabulary.

use super::errors::JunitError;
use super::types::{JunitText, TestFailures};

/// What every `junit` adapter implements.
pub trait JunitPort: std::fmt::Debug + Send + Sync {
    /// The failing and erroring test cases in `text`, in report order; empty when every test passed.
    ///
    /// # Errors
    ///
    /// `Unparsable` when `text` is empty, malformed, or contains no `<testsuite>` or `<testsuites>` root element.
    fn read(&self, text: &JunitText) -> Result<TestFailures, JunitError>;
}
