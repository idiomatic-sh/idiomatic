//! Compare Ruff-backed Python rows against the independent `CPython` dump.
use crate::fixtures::reading::Cell;
/// Compare every declared function, including async and nested definitions, in `CPython` traversal order.
pub(crate) fn oracle(dump: &str, rows: &[Vec<Cell>]) -> Vec<String> {
    let expected: Vec<_> = dump
        .split("FunctionDef(name='")
        .skip(1)
        .map(|piece| piece.split_once('\'').map(|(name, _)| name))
        .collect();
    let observed: Vec<_> = rows
        .iter()
        .map(|row| match row.get(1) {
            Some(Cell::Name(name)) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    if !expected.is_empty() && expected.iter().all(Option::is_some) && expected == observed {
        Vec::new()
    } else {
        vec![format!(
            "CPython function names {expected:?}, provider {observed:?}"
        )]
    }
}
