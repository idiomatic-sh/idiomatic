//! Arena-blanking, scoped capture-name formatting, and deterministic cross-file relation scoping helpers.

use super::super::types::{IndexedPrefix, LabelBuf, RelationDigest, ScopedRelPrefix};
use crate::query_builder::schema::{ColumnName, QueryRelationName};
use crate::query_builder::types::CaptureName;
use crate::query_builder::types::KindSelection;
use crate::select::constants::{DIGIT_BYTES, HEX_BYTES, RULE_SCOPE_PREFIX};
use crate::select::types::{NodeVar, RuleScope, StepNode, VarBinding};
use rustc_hash::FxBuildHasher;
use ryo_relations::table::types::Count;
use std::hash::{BuildHasher as _, Hash, Hasher as _};

/// Construct an empty `StepNode` carrying `kinds` with no predicates, conditions, or bindings.
pub(super) const fn blank_node(kinds: KindSelection) -> StepNode {
    StepNode {
        kinds,
        auto_tests: Vec::new(),
        file_tests: Vec::new(),
        line_tests: Vec::new(),
        joins: Vec::new(),
        conds: Vec::new(),
        binding: VarBinding::Unbound,
    }
}

/// Append decimal representation of `value` onto `buf` without `format!` or `&mut` parameters.
fn append_decimal(mut buf: LabelBuf, value: Count) -> LabelBuf {
    let mut digits = [0_u8; 20_usize];
    let mut len = 0_usize;
    let mut n = value.0;
    if n == 0_usize {
        digits[0] = DIGIT_BYTES[0];
        len = 1_usize;
    } else {
        while n > 0_usize {
            let rem = n % 10_usize;
            if let Some(slot) = digits.get_mut(len)
                && let Some(&digit) = DIGIT_BYTES.get(rem)
            {
                *slot = digit;
            }
            len += 1_usize;
            n /= 10_usize;
        }
    }
    while len > 0_usize {
        len -= 1_usize;
        if let Some(&byte) = digits.get(len) {
            buf.0.push(char::from(byte));
        }
    }
    buf
}

/// Format a deterministic `CaptureName` for `var` (`_var_{ord}`, `_b{ord}`, or `_m{scope}_v{ord}`).
pub(super) fn format_var_capture(var: NodeVar) -> CaptureName {
    var.capture_name()
}

/// Build a deterministic `CaptureName` combining `prefix` and decimal `index`.
pub(super) fn indexed_label(prefix: IndexedPrefix, index: Count) -> CaptureName {
    let mut out = String::with_capacity(prefix.0.len() + 20_usize);
    out.push_str(prefix.0);
    CaptureName::from(append_decimal(LabelBuf(out), index).0)
}

/// Build a deterministic `ColumnName` combining `prefix` and decimal `index`.
pub(super) fn indexed_column(prefix: IndexedPrefix, index: Count) -> ColumnName {
    let mut out = String::with_capacity(prefix.0.len() + 20_usize);
    out.push_str(prefix.0);
    ColumnName::from(append_decimal(LabelBuf(out), index).0)
}

/// Compute a deterministic 64-bit FxHash digest of any hashable selector component.
pub(super) fn digest_of<T: Hash>(value: &T) -> RelationDigest {
    let mut hasher = FxBuildHasher.build_hasher();
    value.hash(&mut hasher);
    RelationDigest(hasher.finish())
}

/// Format a collision-free rule- and arm-scoped synthetic cross-file relation name.
pub(super) fn scoped_relation_name(
    scope: RuleScope,
    arm_index: Count,
    prefix: ScopedRelPrefix,
    digest: RelationDigest,
) -> QueryRelationName {
    let mut out = String::with_capacity(prefix.0.len() + 44_usize);
    out.push_str(prefix.0);
    let mut buf = LabelBuf(out);
    buf = match scope {
        RuleScope::ContentHash => buf,
        RuleScope::Ordinal(ord) => {
            buf.0.push_str(RULE_SCOPE_PREFIX);
            let mut next = append_decimal(buf, ord);
            next.0.push('_');
            next
        }
    };
    if arm_index.0 > 0_usize {
        buf.0.push('a');
        buf = append_decimal(buf, arm_index);
        buf.0.push('_');
    }
    for byte in digest.0.to_be_bytes() {
        let hi = usize::from(byte >> 4_u8);
        let lo = usize::from(byte & 0xf_u8);
        if let Some(&hex) = HEX_BYTES.get(hi) {
            buf.0.push(char::from(hex));
        }
        if let Some(&hex) = HEX_BYTES.get(lo) {
            buf.0.push(char::from(hex));
        }
    }
    QueryRelationName::from(buf.0)
}
