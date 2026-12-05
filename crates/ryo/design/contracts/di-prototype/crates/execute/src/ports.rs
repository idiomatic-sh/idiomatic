//! What execute must be handed besides a store, and the scan body shapes A and B share.

use table::{CellWord, ColumnCount, ColumnNumber, RowCount, RowNumber, TableRead, TableWrite, Tables};

/// Which lines are worth looking at (a stand-in for `screen`).
pub trait Screen: Sync {
    fn keep(&self, line: &str) -> bool;
}

/// Where a line matches, if it does (a stand-in for a rule's program).
pub trait Matcher: Sync {
    fn find(&self, line: &str) -> Option<usize>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Findings {
    pub rows: RowCount,
    pub checksum: u64,
}

/// An answer row: line, column, line length, rule.
pub const WIDTH: ColumnCount = ColumnCount(4);

pub(crate) fn answer_row(line: usize, column: usize, text: &str) -> [CellWord; 4] {
    [CellWord(line as u64), CellWord(column as u64), CellWord(text.len() as u64), CellWord(1)]
}

/// Shapes A and B: one body, monomorphised per store.
pub(crate) fn scan_file<T: Tables>(store: &mut T, screen: &impl Screen, matcher: &impl Matcher, file: &str) -> Findings {
    let mut writer = store.write(WIDTH);
    for (line, text) in file.lines().enumerate() {
        if let Some(column) = matcher.find(text).filter(|_| screen.keep(text)) {
            writer.row(&answer_row(line, column, text));
        }
    }
    let table = writer.finish();
    let findings = checksum(store.read(&table));
    store.release(table);
    findings
}

/// Reads every cell: the per-cell path the benchmark times (static dispatch, inlined).
pub fn checksum<R: TableRead>(reader: R) -> Findings {
    let rows = reader.rows();
    let mut sum = 0u64;
    for row in 0..rows.0 {
        for column in 0..WIDTH.0 {
            let cell = reader.cell(RowNumber(row), ColumnNumber(column));
            sum = sum.wrapping_mul(31).wrapping_add(cell.0);
        }
    }
    Findings { rows, checksum: sum }
}

/// The same loop through a vtable: one indirect call per cell (shape C).
pub fn checksum_dyn(reader: &dyn TableRead) -> Findings {
    let rows = reader.rows();
    let mut sum = 0u64;
    for row in 0..rows.0 {
        for column in 0..WIDTH.0 {
            let cell = reader.cell(RowNumber(row), ColumnNumber(column));
            sum = sum.wrapping_mul(31).wrapping_add(cell.0);
        }
    }
    Findings { rows, checksum: sum }
}
