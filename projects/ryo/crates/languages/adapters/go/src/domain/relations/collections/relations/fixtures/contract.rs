//! Require every cell and preserve the multiplicity of identical rows.

use crate::lib_test::observe::Cell;
/// Compare the full answer with the typed reference for this relation.
pub(crate) fn check(rows: &[Vec<Cell>], folder: &str) {
    let mut expected = crate::fixtures::stated_relations()
        .into_iter()
        .find(|reference| reference.relation == folder)
        .expect("missing relation fixture");
    expected.rows.sort();
    assert_eq!(rows, expected.rows, "{folder}");
}
