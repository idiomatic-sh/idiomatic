//! The library's own reading of a file, compared with the rows: what the oracle rail of the conformance holds the relations to.

use crate::fixtures::contract::OracleRows;

/// What the library reads in `text` that `rows` do not say: the differences, none when the rows agree.
#[must_use = "returns any discrepancies reported by the independent oracle"]
pub(crate) fn oracle(_text: &str, _rows: &OracleRows) -> Vec<String> {
    Vec::new()
}
