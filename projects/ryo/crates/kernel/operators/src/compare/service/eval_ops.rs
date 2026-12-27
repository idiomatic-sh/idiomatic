//! Pure scalar text transforms, hashable join-key normalization, and composite join-key evaluation.

use super::super::errors::CompareExecError;
use super::super::schema::{CompareCell, CompiledJoinKeyPair};
use super::eval::{BoundRow, EvalOutcome, eval_expr};
use ryo_language::Offset;
use std::borrow::Cow;

/// Lowercase hexadecimal digit table for fixed-width natural-key length prefixes.
const HEX_CHARS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];

/// Normalized hashable key cell (`Text` and `File` share `KeyCell::Str` for cross-column joins).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum KeyCell {
    /// UTF-8 string value (normalized from `CompareCell::Text` or `CompareCell::File`).
    Str(Box<str>),
    /// Signed 64-bit integer value.
    Num(i64),
    /// File-qualified byte span.
    Span {
        /// File path.
        file: Box<str>,
        /// Inclusive start byte offset.
        start: Offset,
        /// Exclusive end byte offset.
        end: Offset,
    },
}

/// Outcome of converting a `CompareCell` into a hashable `KeyCell`.
pub(super) enum KeyCellOutcome {
    /// Cell had a concrete hashable value.
    Cell(KeyCell),
    /// Cell was `CompareCell::Absent`.
    Absent,
}

/// Composite hash key over one or more equi-join key expressions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct JoinKey(pub(super) Box<[KeyCell]>);

/// Result of computing a composite hash key over a row tuple.
pub(super) enum KeyOutcome {
    /// Every key expression produced a concrete key cell.
    Ready(JoinKey),
    /// At least one key expression was absent (row cannot participate in the equi-join).
    Absent,
}

/// Evaluate either the `probe_expr` or `build_expr` side of every key pair to form a composite `JoinKey`.
#[derive(Clone, Copy)]
pub(super) enum KeySide {
    /// Evaluate `pair.probe_expr` against outer/joined rows.
    Probe,
    /// Evaluate `pair.build_expr` against the newly indexed row.
    Build,
}

/// Normalize one `CompareCell` into a `KeyCell`, preserving explicit `Absent`.
pub(super) fn cell_to_key(cell: &CompareCell) -> KeyCellOutcome {
    match cell {
        CompareCell::Absent => KeyCellOutcome::Absent,
        CompareCell::Text(text) | CompareCell::File(text) => {
            KeyCellOutcome::Cell(KeyCell::Str(text.clone()))
        }
        CompareCell::Number(num) => KeyCellOutcome::Cell(KeyCell::Num(*num)),
        CompareCell::Span { file, start, end } => KeyCellOutcome::Cell(KeyCell::Span {
            file: file.clone(),
            start: *start,
            end: *end,
        }),
    }
}

/// Lowercase a borrowed or owned UTF-8 string in place when ASCII-owned or in one pass otherwise.
pub(super) fn lower_cow_str(text: Cow<'_, str>) -> String {
    if text.is_ascii() {
        let mut buf = text.into_owned();
        buf.make_ascii_lowercase();
        buf
    } else {
        let mut buf = String::with_capacity(text.len());
        for ch in text.chars() {
            buf.extend(ch.to_lowercase());
        }
        buf
    }
}

/// Count Unicode scalar values in a valid UTF-8 string without scanning when ASCII.
pub(super) fn utf8_char_len(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.bytes()
            .filter(|&byte| (byte & 0b1100_0000) != 0b1000_0000)
            .count()
    }
}

/// Active digit-run scanner state for single-pass `natural_key` encoding.
#[derive(Clone, Copy)]
enum DigitRun {
    /// Currently outside an ASCII digit run.
    Outside,
    /// Currently inside an ASCII digit run starting at byte offset `start`.
    Inside(usize),
}

/// Output buffer encoding length-prefixed numeric runs for natural sorting without `format!`.
struct NaturalKeyBuf(String);

impl NaturalKeyBuf {
    /// Append one contiguous ASCII digit slice with its 8-hex-digit length prefix (zero loops).
    fn push_digit_run(&mut self, run: &str) {
        let sig = run.trim_start_matches('0');
        let digits = if sig.is_empty() { "0" } else { sig };
        let len_u32 = u32::try_from(digits.len()).unwrap_or(u32::MAX);
        let [b0, b1, b2, b3] = len_u32.to_be_bytes();
        self.0.push('\x01');
        let nibbles = [
            b0 >> 4_u8,
            b0 & 0x0f_u8,
            b1 >> 4_u8,
            b1 & 0x0f_u8,
            b2 >> 4_u8,
            b2 & 0x0f_u8,
            b3 >> 4_u8,
            b3 & 0x0f_u8,
        ];
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[0])) {
            self.0.push(ch);
        }
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[1])) {
            self.0.push(ch);
        }
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[2])) {
            self.0.push(ch);
        }
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[3])) {
            self.0.push(ch);
        }
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[4])) {
            self.0.push(ch);
        }
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[5])) {
            self.0.push(ch);
        }
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[6])) {
            self.0.push(ch);
        }
        if let Some(&ch) = HEX_CHARS.get(usize::from(nibbles[7])) {
            self.0.push(ch);
        }
        self.0.push_str(digits);
        self.0.push('\x00');
    }
}

/// Compute natural sort key encoding embedded ASCII digit runs numerically in a single linear pass.
pub(super) fn natural_key(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = NaturalKeyBuf(String::with_capacity(raw.len() + 16_usize));
    let mut run = DigitRun::Outside;
    let mut pos = 0_usize;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() {
            if matches!(run, DigitRun::Outside) {
                run = DigitRun::Inside(pos);
            }
            pos += 1_usize;
        } else {
            if let DigitRun::Inside(start) = run {
                if let Some(slice) = raw.get(start..pos) {
                    out.push_digit_run(slice);
                }
                run = DigitRun::Outside;
            }
            if let Some(ch) = raw.get(pos..).and_then(|rest| rest.chars().next()) {
                out.0.push(ch);
                pos += ch.len_utf8();
            } else {
                pos += 1_usize;
            }
        }
    }
    if let DigitRun::Inside(start) = run
        && let Some(slice) = raw.get(start..pos)
    {
        out.push_digit_run(slice);
    }
    out.0
}

/// Compute a composite `JoinKey` for one row binding state.
pub(super) fn eval_join_key(
    key_pairs: &[CompiledJoinKeyPair],
    side: KeySide,
    rows: &[BoundRow<'_>],
) -> Result<KeyOutcome, CompareExecError> {
    let mut cells = Vec::with_capacity(key_pairs.len());
    for pair in key_pairs {
        let expr = match side {
            KeySide::Probe => &pair.probe_expr,
            KeySide::Build => &pair.build_expr,
        };
        match eval_expr(expr, rows)? {
            EvalOutcome::Value(val) => cells.push(val.to_key_cell()?),
            EvalOutcome::Absent => return Ok(KeyOutcome::Absent),
        }
    }
    Ok(KeyOutcome::Ready(JoinKey(cells.into_boxed_slice())))
}
