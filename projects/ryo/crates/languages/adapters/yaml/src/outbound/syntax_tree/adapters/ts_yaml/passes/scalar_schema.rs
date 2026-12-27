//! YAML 1.2 integer parsing and canonical mapping entry reordering for `ts_yaml` facts.

use super::super::constants::{HEX_PREFIX, OCT_PREFIX};
use super::super::types::FactMiss;

/// Parse a YAML 1.2 integer scalar (decimal, `0x`, `0o`, optional sign).
pub(super) fn parse_yaml_int(raw: &str) -> Result<i64, FactMiss> {
    if let Some(hex) = raw.strip_prefix(HEX_PREFIX) {
        return i64::from_str_radix(hex, 16_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    if let Some(oct) = raw.strip_prefix(OCT_PREFIX) {
        return i64::from_str_radix(oct, 8_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    raw.parse::<i64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Overflow
    })
}

/// Byte offsets of one canonicalized mapping entry `<canonical_key>:<canonical_val>` inside `CanonicalScratch::out`.
#[derive(Clone, Copy, Debug)]
pub(super) struct CanonicalMapEntry {
    /// Start offset relative to the enclosing mapping's `out_start`.
    pub(super) key_rel_start: usize,
    /// Exclusive end offset of the key portion relative to `out_start`.
    pub(super) key_rel_end: usize,
    /// Exclusive end offset of the full `<key>:<val>` entry relative to `out_start`.
    pub(super) entry_rel_end: usize,
    /// Original source start byte of the entry for deterministic tie-breaking.
    pub(super) source_start: u32,
}

/// Reusable scratch buffers for iterative order-independent canonical mapping serialization.
pub(super) struct CanonicalScratch {
    /// Main canonical UTF-8 output buffer.
    pub(super) out: String,
    /// Stack of completed mapping entry ranges awaiting sorting at mapping close.
    pub(super) entries: Vec<CanonicalMapEntry>,
    /// Reusable temporary buffer holding the unsorted mapping slice during entry reordering.
    pub(super) reorder_buf: String,
}

impl CanonicalScratch {
    /// Construct empty canonicalization scratch storage with zero upfront heap allocations.
    pub(super) const fn empty() -> Self {
        Self {
            out: String::new(),
            entries: Vec::new(),
            reorder_buf: String::new(),
        }
    }

    /// Clear all scratch buffers and shrink oversized capacities back to bounded caps.
    pub(super) fn clear_and_cap(&mut self, max_out_bytes: usize) {
        self.out.clear();
        if self.out.capacity() > max_out_bytes {
            self.out.shrink_to(max_out_bytes);
        }
        self.entries.clear();
        if self.entries.capacity() > 256_usize {
            self.entries.shrink_to(256_usize);
        }
        self.reorder_buf.clear();
        if self.reorder_buf.capacity() > 4_096_usize {
            self.reorder_buf.shrink_to(4_096_usize);
        }
    }

    /// Append a quoted escaped string into `self.out`.
    pub(super) fn write_quoted(&mut self, text: &str) {
        self.out.push('"');
        for ch in text.chars() {
            match ch {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                other => self.out.push(other),
            }
        }
        self.out.push('"');
    }

    /// Append `text` folded to ASCII lowercase into `self.out` without allocating.
    pub(super) fn push_ascii_lowercase(&mut self, text: &str) {
        for ch in text.chars() {
            self.out.push(ch.to_ascii_lowercase());
        }
    }

    /// Sort the mapping entries recorded in `entries[entry_base..]` and rewrite `out[out_start..]` as `{k0:v0,k1:v1,...}`.
    pub(super) fn finish_mapping(
        &mut self,
        entry_base: usize,
        out_start: usize,
    ) -> Result<(), FactMiss> {
        self.reorder_buf.clear();
        if self.reorder_buf.capacity() > 4_096_usize {
            self.reorder_buf.shrink_to(4_096_usize);
        }
        let Some(raw_slice) = self.out.get(out_start..) else {
            return Err(FactMiss::Invariant);
        };
        self.reorder_buf.push_str(raw_slice);
        self.out.truncate(out_start);
        if self.out.capacity() > 65_536_usize && self.out.is_empty() {
            self.out.shrink_to(65_536_usize);
        }

        let Some(slice) = self.entries.get_mut(entry_base..) else {
            return Err(FactMiss::Invariant);
        };
        let buf = self.reorder_buf.as_str();
        slice.sort_unstable_by(|lhs, rhs| {
            let lhs_key = buf.get(lhs.key_rel_start..lhs.key_rel_end);
            let rhs_key = buf.get(rhs.key_rel_start..rhs.key_rel_end);
            lhs_key
                .cmp(&rhs_key)
                .then_with(|| lhs.source_start.cmp(&rhs.source_start))
        });

        self.out.push('{');
        for (idx, entry) in slice.iter().enumerate() {
            if idx > 0_usize {
                self.out.push(',');
            }
            let Some(entry_text) = buf.get(entry.key_rel_start..entry.entry_rel_end) else {
                return Err(FactMiss::Invariant);
            };
            self.out.push_str(entry_text);
        }
        self.out.push('}');

        self.entries.truncate(entry_base);
        if self.entries.capacity() > 256_usize && entry_base == 0_usize {
            self.entries.shrink_to(256_usize);
        }
        Ok(())
    }
}
