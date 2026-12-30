//! YAML 1.2 integer parsing and canonical mapping entry reordering for `ts_yaml` facts.

use super::super::constants::{
    ESCAPED_BACKSLASH, ESCAPED_CR, ESCAPED_DOUBLE_QUOTE, ESCAPED_LF, ESCAPED_TAB,
    EXPR_OUT_HARD_CAP, EXPR_REORDER_RETAIN_BYTES, EXPR_STACK_RETAIN_CAP, HEX_PREFIX, OCT_PREFIX,
};
use super::super::types::{ByteLen, CanonicalScratch, EntryIndex, FactMiss, YamlInt, YamlSlice};

/// Parse a YAML 1.2 integer scalar (decimal, `0x`, `0o`, optional sign).
pub(super) fn parse_yaml_int(raw: YamlSlice<'_>) -> Result<YamlInt, FactMiss> {
    if let Some(hex) = raw.0.strip_prefix(HEX_PREFIX) {
        return i64::from_str_radix(hex, 16_u32)
            .map(YamlInt)
            .map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Overflow
            });
    }
    if let Some(oct) = raw.0.strip_prefix(OCT_PREFIX) {
        return i64::from_str_radix(oct, 8_u32).map(YamlInt).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    raw.0.parse::<i64>().map(YamlInt).map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Overflow
    })
}

/// Clear all canonical scratch buffers and shrink oversized capacities back to bounded caps.
pub(super) fn clear_and_cap(scratch: &mut CanonicalScratch, max_out_bytes: ByteLen) {
    scratch.out.0.clear();
    if scratch.out.0.capacity() > max_out_bytes.0 {
        scratch.out.0.shrink_to(max_out_bytes.0);
    }
    scratch.entries.clear();
    if scratch.entries.capacity() > EXPR_STACK_RETAIN_CAP {
        scratch.entries.shrink_to(EXPR_STACK_RETAIN_CAP);
    }
    scratch.reorder_buf.0.clear();
    if scratch.reorder_buf.0.capacity() > EXPR_REORDER_RETAIN_BYTES {
        scratch.reorder_buf.0.shrink_to(EXPR_REORDER_RETAIN_BYTES);
    }
}

/// Append a quoted escaped string into `scratch.out`.
pub(super) fn write_quoted(scratch: &mut CanonicalScratch, text: YamlSlice<'_>) {
    scratch.out.0.push('"');
    for ch in text.0.chars() {
        match ch {
            '"' => scratch.out.0.push_str(ESCAPED_DOUBLE_QUOTE),
            '\\' => scratch.out.0.push_str(ESCAPED_BACKSLASH),
            '\n' => scratch.out.0.push_str(ESCAPED_LF),
            '\r' => scratch.out.0.push_str(ESCAPED_CR),
            '\t' => scratch.out.0.push_str(ESCAPED_TAB),
            other => scratch.out.0.push(other),
        }
    }
    scratch.out.0.push('"');
}

/// Append `text` folded to ASCII lowercase into `scratch.out` without allocating.
pub(super) fn push_ascii_lowercase(scratch: &mut CanonicalScratch, text: YamlSlice<'_>) {
    for ch in text.0.chars() {
        scratch.out.0.push(ch.to_ascii_lowercase());
    }
}

/// Sort the mapping entries recorded in `entries[entry_base..]` and rewrite `out[out_start..]` as `{k0:v0,k1:v1,...}`.
pub(super) fn finish_mapping(
    scratch: &mut CanonicalScratch,
    entry_base: EntryIndex,
    out_start: ByteLen,
) -> Result<(), FactMiss> {
    scratch.reorder_buf.0.clear();
    if scratch.reorder_buf.0.capacity() > EXPR_REORDER_RETAIN_BYTES {
        scratch.reorder_buf.0.shrink_to(EXPR_REORDER_RETAIN_BYTES);
    }
    let Some(raw_slice) = scratch.out.0.get(out_start.0..) else {
        return Err(FactMiss::Invariant);
    };
    scratch.reorder_buf.0.push_str(raw_slice);
    scratch.out.0.truncate(out_start.0);
    if scratch.out.0.capacity() > EXPR_OUT_HARD_CAP && scratch.out.0.is_empty() {
        scratch.out.0.shrink_to(EXPR_OUT_HARD_CAP);
    }

    let Some(slice) = scratch.entries.get_mut(entry_base.0..) else {
        return Err(FactMiss::Invariant);
    };
    let buf = scratch.reorder_buf.0.as_str();
    slice.sort_unstable_by(|lhs, rhs| {
        let lhs_key = buf.get(lhs.key_rel_start.0..lhs.key_rel_end.0);
        let rhs_key = buf.get(rhs.key_rel_start.0..rhs.key_rel_end.0);
        lhs_key
            .cmp(&rhs_key)
            .then_with(|| lhs.source_start.cmp(&rhs.source_start))
    });

    scratch.out.0.push('{');
    for (idx, entry) in slice.iter().enumerate() {
        if idx > 0_usize {
            scratch.out.0.push(',');
        }
        let Some(entry_text) = buf.get(entry.key_rel_start.0..entry.entry_rel_end.0) else {
            return Err(FactMiss::Invariant);
        };
        scratch.out.0.push_str(entry_text);
    }
    scratch.out.0.push('}');

    scratch.entries.truncate(entry_base.0);
    if scratch.entries.capacity() > EXPR_STACK_RETAIN_CAP && entry_base.0 == 0_usize {
        scratch.entries.shrink_to(EXPR_STACK_RETAIN_CAP);
    }
    Ok(())
}
