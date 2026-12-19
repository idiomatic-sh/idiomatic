//! Check cell bounds and account for trailing lines without copying source bytes.
use super::super::types::ExtentBounds;
use crate::scan::constants::{FILE_COLUMN_NAME, NULL_WORD};
use crate::scan::errors::ProviderFault;
use crate::scan::types::FileBytes;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::cells::types::NodeId;
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Count};
/// Validates every cell of one column against `bounds`.
#[must_use = "Return a Provider refusal whenever a ProviderFault is detected."]
pub(super) fn check_column_extent(
    kind: CellKind,
    col_name: NameRef<'_>,
    cells: impl Iterator<Item = CellWord>,
    bounds: ExtentBounds,
) -> Option<ProviderFault> {
    let home = u64::from(u32::from(bounds.home));
    let elem_limit = u64::try_from(usize::from(bounds.elements)).unwrap_or(u64::MAX);
    let byte_limit = u64::try_from(usize::from(bounds.bytes)).unwrap_or(u64::MAX);
    let diag_base = u64::from(u32::from(NodeId::DIAGNOSTIC_BASE));
    let absent_span = (u64::from(u32::from(ByteSpan::NO_SPAN.start)) << 32_u32)
        | u64::from(u32::from(ByteSpan::NO_SPAN.end));
    let col_str: &str = col_name.into();

    match kind {
        CellKind::Node => {
            for raw in cells.map(u64::from) {
                if raw == NULL_WORD {
                    continue;
                }
                if (raw >> 32_u32) != home {
                    return Some(ProviderFault::NodeOfAnotherFile);
                }
                let local = raw & u64::from(u32::MAX);
                if local < diag_base && local >= elem_limit {
                    return Some(ProviderFault::NodeOutsideTable);
                }
            }
            None
        }
        CellKind::Span => {
            for raw in cells.map(u64::from) {
                if raw == NULL_WORD || raw == absent_span {
                    continue;
                }
                let start = raw >> 32_u32;
                let end = raw & u64::from(u32::MAX);
                if end < start || end > byte_limit {
                    return Some(ProviderFault::SpanOutsideFile);
                }
            }
            None
        }
        CellKind::File if col_str == FILE_COLUMN_NAME => {
            for raw in cells.map(u64::from) {
                if raw != NULL_WORD && raw != home {
                    return Some(ProviderFault::FileNotVisited);
                }
            }
            None
        }
        CellKind::File | CellKind::Symbol | CellKind::Number | CellKind::Flag => None,
    }
}

/// Counts lines in a file byte slice: number of `\n` plus one if the last byte is not `\n`.
#[must_use = "Write the computed line count into the engine line-count relation."]
pub(super) fn count_lines(bytes: FileBytes<'_>) -> Count {
    let raw: &[u8] = bytes.into();
    let mut newlines = 0_usize;
    for &byte in raw {
        if byte == b'\n' {
            newlines += 1_usize;
        }
    }
    let trailing = usize::from(raw.last().is_some_and(|&byte| byte != b'\n'));
    Count::from(newlines.saturating_add(trailing))
}

/// Count source bytes before a possible LF or CRLF terminator.
pub(super) fn line_length(bytes: FileBytes<'_>) -> Count {
    let line: &[u8] = bytes.into();
    let content = match line.split_last().filter(|(byte, _)| **byte == b'\n') {
        Some((_, text)) => text
            .split_last()
            .filter(|(byte, _)| **byte == b'\r')
            .map_or(text, |(_, body)| body),
        None => line,
    };
    Count::from(content.len())
}
