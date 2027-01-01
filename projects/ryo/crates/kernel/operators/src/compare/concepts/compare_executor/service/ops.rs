//! Pure scalar text transforms, length-prefixed tuple encoding, and hashable cell normalization.

use super::super::super::super::schema::EvalCell;
use super::super::super::ir::schema::{
    CharCount, CompareTextSlice, EncodedTuple, NaturalKeyPos, ScalarInt, TextCow, TextKey,
    TextOwned,
};
use super::super::constants::HEX_CHARS;
use super::super::types::{DigitRun, KeyCell, KeyCellOutcome, NaturalKeyBuf};

/// Normalize a `EvalCell` into a hashable `KeyCell` (`Text` and `File` share `KeyCell::Str`).
pub(super) fn cell_to_key_cell(cell: &EvalCell) -> KeyCellOutcome {
    match cell {
        EvalCell::Absent => KeyCellOutcome::Absent,
        EvalCell::Text(text) | EvalCell::File(text) => {
            KeyCellOutcome::Cell(KeyCell::Str(TextKey(text.clone())))
        }
        EvalCell::Number(num) => KeyCellOutcome::Cell(KeyCell::Num(ScalarInt(*num))),
        EvalCell::Span { file, start, end } => KeyCellOutcome::Cell(KeyCell::Span {
            file: TextKey(file.clone()),
            start: *start,
            end: *end,
        }),
        EvalCell::Witness(id) => KeyCellOutcome::Cell(KeyCell::Witness(*id)),
    }
}

/// Encode a fixed-arity string tuple slice into a length-prefixed `EncodedTuple`.
pub(super) fn encode_tuple(items: &[CompareTextSlice<'_>]) -> EncodedTuple {
    let prefix_width = 1_usize + size_of::<usize>();
    let total_len: usize = items.iter().map(|item| prefix_width + item.0.len()).sum();
    let mut buf = Vec::with_capacity(total_len);
    for item in items {
        let bytes = item.0.as_bytes();
        buf.push(0x01_u8);
        buf.extend_from_slice(&bytes.len().to_le_bytes());
        buf.extend_from_slice(bytes);
    }
    EncodedTuple(buf.into_boxed_slice())
}

/// Lowercase UTF-8 text using an in-place ASCII fast path.
pub(super) fn lower_text(text: TextCow<'_>) -> TextOwned {
    if text.0.is_ascii() {
        let mut buf = text.0.into_owned();
        buf.make_ascii_lowercase();
        TextOwned(buf)
    } else {
        let mut buf = String::with_capacity(text.0.len());
        for ch in text.0.chars() {
            buf.extend(ch.to_lowercase());
        }
        TextOwned(buf)
    }
}

/// Count Unicode scalar values without scanning when `text` is pure ASCII.
pub(super) fn utf8_char_len(text: CompareTextSlice<'_>) -> CharCount {
    if text.0.is_ascii() {
        CharCount(text.0.len())
    } else {
        CharCount(
            text.0
                .bytes()
                .filter(|&byte| (byte & 0b1100_0000) != 0b1000_0000)
                .count(),
        )
    }
}

impl NaturalKeyBuf {
    /// Append one contiguous ASCII digit run with its 16-hex-char length prefix to `self`.
    fn push_digit_run(&mut self, run: CompareTextSlice<'_>) {
        let sig = run.0.trim_start_matches('0');
        let digit_len = if sig.is_empty() { 1_usize } else { sig.len() };
        self.0.push('\x01');
        let be = digit_len.to_be_bytes();
        let push_byte = |out: &mut Self, idx: NaturalKeyPos| {
            let byte = match be.get(idx.0) {
                Some(&val) => val,
                None => 0_u8,
            };
            let hi = match HEX_CHARS.get(usize::from(byte >> 4_u8)) {
                Some(&ch) => ch,
                None => '0',
            };
            let lo = match HEX_CHARS.get(usize::from(byte & 0x0f_u8)) {
                Some(&ch) => ch,
                None => '0',
            };
            out.0.push(hi);
            out.0.push(lo);
        };
        push_byte(self, NaturalKeyPos(0_usize));
        push_byte(self, NaturalKeyPos(1_usize));
        push_byte(self, NaturalKeyPos(2_usize));
        push_byte(self, NaturalKeyPos(3_usize));
        push_byte(self, NaturalKeyPos(4_usize));
        push_byte(self, NaturalKeyPos(5_usize));
        push_byte(self, NaturalKeyPos(6_usize));
        push_byte(self, NaturalKeyPos(7_usize));
        if sig.is_empty() {
            self.0.push('0');
        } else {
            self.0.push_str(sig);
        }
        self.0.push('\x00');
    }
}

/// Encode embedded ASCII digit runs numerically in a single linear pass for natural sorting.
pub(super) fn natural_key(raw: CompareTextSlice<'_>) -> TextOwned {
    let bytes = raw.0.as_bytes();
    let mut out = NaturalKeyBuf(String::with_capacity(raw.0.len() + 20_usize));
    let mut run = DigitRun::Outside;
    let mut pos = 0_usize;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() {
            if matches!(run, DigitRun::Outside) {
                run = DigitRun::Inside(NaturalKeyPos(pos));
            }
            pos += 1_usize;
        } else {
            if let DigitRun::Inside(start) = run {
                if let Some(slice) = raw.0.get(start.0..pos) {
                    out.push_digit_run(CompareTextSlice(slice));
                }
                run = DigitRun::Outside;
            }
            if let Some(ch) = raw.0.get(pos..).and_then(|rest| rest.chars().next()) {
                out.0.push(ch);
                pos += ch.len_utf8();
            } else {
                pos += 1_usize;
            }
        }
    }
    if let DigitRun::Inside(start) = run
        && let Some(slice) = raw.0.get(start.0..pos)
    {
        out.push_digit_run(CompareTextSlice(slice));
    }
    TextOwned(out.0)
}
