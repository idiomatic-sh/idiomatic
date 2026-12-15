//! Source-coverage law for the Python walk: its own-file tokens must span contiguous byte ranges
//! from zero through the fixture length.

use ryo_language::{Count, FileColumns, Offset, Position};

/// The id of an element by its index.
fn id(index: usize) -> Position {
    Position::from(u32::try_from(index).unwrap_or(u32::MAX))
}

/// Records one violated coverage invariant at `at`.
fn broken(found: &mut Vec<String>, law: &str, at: Position) {
    found.push(format!("{law} at {}", u32::from(at)));
}

/// Checks that Python's own-file tokens cover `0..length` contiguously with no gaps or overlaps.
#[must_use = "caller asserts the returned list of broken laws is empty"]
pub(crate) fn broken_laws(table: &FileColumns, _kinds: Count, length: Offset) -> Vec<String> {
    let mut found = Vec::new();
    let nodes = usize::from(ryo_language::FileSummary::from(table).nodes);
    let count = super::walking::walked_own_count(table);
    let mut reached = Offset::from(0_u32);
    for index in nodes..count {
        let at = id(index);
        let span = ryo_language::Element::from((table, at)).span;
        if usize::try_from(u32::from(ryo_language::Element::from((table, at)).parent))
            .unwrap_or(usize::MAX)
            >= nodes
        {
            broken(&mut found, "a token is under no node", at);
        }
        if span.start != reached || span.end < span.start {
            broken(&mut found, "the tokens leave a gap or go back", at);
        }
        reached = span.end;
    }
    if count > nodes && reached != length {
        broken(
            &mut found,
            "the tokens stop before the end of the file",
            id(count),
        );
    }
    found
}
