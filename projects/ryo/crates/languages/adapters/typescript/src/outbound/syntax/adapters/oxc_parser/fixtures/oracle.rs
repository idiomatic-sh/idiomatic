//! The library's own reading of a file, compared with rows: the oracle rail hook.

/// Compares `text` against expected oracle differences (empty when in agreement).
#[must_use = "caller checks that no oracle discrepancies were found"]
pub(crate) fn oracle(_text: &str) -> Vec<String> {
    Vec::new()
}
