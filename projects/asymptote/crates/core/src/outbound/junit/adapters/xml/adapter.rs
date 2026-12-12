//! The junit port, implemented with a zero-dependency XML reader: a tool's `JUnit` report read through the model of it.

use super::constants::NOTHING;
use super::schemas::read;
use crate::outbound::junit::errors::JunitError;
use crate::outbound::junit::interface::JunitPort;
use crate::outbound::junit::types::{JunitText, TestFailures};

/// The pure XML adapter.
#[derive(Debug)]
pub(crate) struct JunitXmlAdapter;

impl JunitPort for JunitXmlAdapter {
    fn read(&self, text: &JunitText) -> Result<TestFailures, JunitError> {
        if text.0.trim().is_empty() {
            return Err(JunitError::Unparsable {
                reason: NOTHING.to_owned(),
            });
        }
        read(&text.0).map_err(|reason| JunitError::Unparsable { reason })
    }
}
