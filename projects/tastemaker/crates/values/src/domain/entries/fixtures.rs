//! The test support of the `entries` concept.

use super::types::{Value, ValueText, ValueWriter};
use std::sync::OnceLock;

/// Records the first unexpected request to write a parameter.
#[derive(Debug, Default)]
pub struct ParameterProbe(OnceLock<Value>);

impl ValueWriter for ParameterProbe {
    fn write(&self, value: &Value) -> ValueText {
        let first = self.0.get_or_init(|| value.clone());
        ValueText(format!("{first:?}"))
    }
}

/// Exercise a case that declares no parameters.
///
/// # Panics
/// Fails the case if the subject asks to write a parameter.
pub fn without_params<T>(exercise: impl FnOnce(&ParameterProbe) -> T) -> T {
    let writer = ParameterProbe::default();
    let answer = exercise(&writer);
    assert_eq!(writer.0.get(), None, "unexpected parameter");
    answer
}
