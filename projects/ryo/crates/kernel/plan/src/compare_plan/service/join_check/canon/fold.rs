//! Algebraic leaf and single-operator folding helpers for canonicalized Stage-2 expressions.

use super::{CanonCellType, CanonExpr, TextRunState};
use crate::compare_plan::service::regex_check::{CaptureConstancy, classify_capture_constancy};
use crate::compare_plan::types::{CompareColumnRef, CompareExpr};
use std::collections::BTreeMap;

/// Mutable accumulator for normalizing additive/subtractive integer combinations.
struct LinearAcc {
    /// Folded integer constant term.
    constant: i128,
    /// Map from canonical base term to accumulated signed coefficient.
    terms: BTreeMap<CanonExpr, i128>,
}

impl LinearAcc {
    /// Fold one already-canonicalized operand multiplied by `sign` (`+1` or `-1`).
    fn add_canon(&mut self, mut canon: CanonExpr, sign: i128) {
        if let CanonExpr::Number(val) = canon {
            self.constant = self.constant.saturating_add(sign * val);
        } else if let CanonExpr::Linear {
            constant,
            ref mut terms,
        } = canon
        {
            self.constant = self.constant.saturating_add(sign * constant);
            let moved_terms = std::mem::take(terms);
            for (term, coeff) in moved_terms {
                self.add_term(term, sign * coeff);
            }
        } else {
            self.add_term(canon, sign);
        }
    }

    /// Accumulate `delta` into the coefficient for `term`, removing zeroed terms.
    fn add_term(&mut self, term: CanonExpr, delta: i128) {
        match self.terms.get(&term) {
            Some(&val) => {
                let updated = val.saturating_add(delta);
                if updated == 0_i128 {
                    let removed = self.terms.remove(&term);
                    debug_assert!(removed.is_some(), "term present in BTreeMap before remove");
                } else {
                    self.terms.extend([(term, updated)]);
                }
            }
            None => {
                if delta != 0_i128 {
                    self.terms.extend([(term, delta)]);
                }
            }
        }
    }

    /// Freeze the accumulated linear combination into its simplest `CanonExpr`.
    fn into_canon(mut self) -> CanonExpr {
        if self.terms.is_empty() {
            return CanonExpr::Number(self.constant);
        }
        if self.constant == 0_i128
            && self.terms.len() == 1_usize
            && let Some((term, coeff)) = self.terms.pop_first()
        {
            if coeff == 1_i128 {
                return term;
            }
            return CanonExpr::Linear {
                constant: 0_i128,
                terms: vec![(term, coeff)],
            };
        }
        CanonExpr::Linear {
            constant: self.constant,
            terms: self.terms.into_iter().collect(),
        }
    }
}

/// Combine two canonicalized operands into a normalized linear expression (`lhs + sign * rhs`).
pub(super) fn combine_linear(lhs: CanonExpr, rhs: CanonExpr, sign: i128) -> CanonExpr {
    let mut acc = LinearAcc {
        constant: 0_i128,
        terms: BTreeMap::new(),
    };
    acc.add_canon(lhs, 1_i128);
    acc.add_canon(rhs, sign);
    acc.into_canon()
}

/// Single-buffer streaming folder merging adjacent text literals in flattened concatenations.
struct ConcatFolder {
    /// Folded output parts.
    folded: Vec<CanonExpr>,
    /// Coalesced adjacent text literal run.
    text_buf: String,
    /// Whether `text_buf` holds pending text.
    text_run: TextRunState,
}

impl ConcatFolder {
    /// Append one part directly into `folded`, coalescing adjacent `CanonExpr::Text` parts.
    fn push_part(&mut self, part: CanonExpr) {
        if let CanonExpr::Text(text) = &part {
            self.text_buf.push_str(text.as_ref());
            self.text_run = TextRunState::Pending;
        } else {
            if self.text_run == TextRunState::Pending {
                self.folded
                    .push(CanonExpr::Text(Box::from(self.text_buf.as_str())));
                self.text_buf.clear();
                self.text_buf.shrink_to(256_usize);
                self.text_run = TextRunState::Empty;
            }
            self.folded.push(part);
        }
    }

    /// Append one side (flattening a nested `CanonExpr::Concat` without allocating a temporary `Vec`).
    fn push_side(&mut self, mut side: CanonExpr) {
        if let CanonExpr::Concat(ref mut sub) = side {
            let moved = std::mem::take(sub);
            self.folded.reserve(moved.len());
            for part in moved {
                self.push_part(part);
            }
        } else {
            self.push_part(side);
        }
    }

    /// Finalize the folded concatenation.
    fn finish(mut self) -> CanonExpr {
        if self.text_run == TextRunState::Pending {
            self.folded
                .push(CanonExpr::Text(Box::from(self.text_buf.as_str())));
        }
        if self.folded.len() == 1_usize
            && let Some(single) = self.folded.pop()
        {
            single
        } else {
            CanonExpr::Concat(self.folded)
        }
    }
}

/// Flatten and constant-fold two canonicalized concatenation operands using a single buffer.
pub(super) fn fold_concat(lhs: CanonExpr, rhs: CanonExpr) -> CanonExpr {
    let mut folder = ConcatFolder {
        folded: Vec::with_capacity(2),
        text_buf: String::with_capacity(16),
        text_run: TextRunState::Empty,
    };
    folder.push_side(lhs);
    folder.push_side(rhs);
    folder.finish()
}

/// Canonicalize a non-compound leaf `CompareExpr`.
pub(super) fn canonicalize_leaf(expr: &CompareExpr) -> CanonExpr {
    match expr {
        CompareExpr::Column(CompareColumnRef {
            binding,
            column,
            cell_type,
        }) => CanonExpr::Column(
            usize::from(*binding),
            usize::from(*column),
            CanonCellType::from(*cell_type),
        ),
        CompareExpr::Text(word) => CanonExpr::Text(Box::from(word.as_ref())),
        CompareExpr::Number(num) => CanonExpr::Number(i128::from(i64::from(*num))),
        CompareExpr::TextSet(items) => {
            CanonExpr::TextSet(items.iter().map(|item| Box::from(item.as_ref())).collect())
        }
        CompareExpr::NumberSet(items) => {
            CanonExpr::NumberSet(items.iter().map(|item| i64::from(*item)).collect())
        }
        CompareExpr::TupleSet(rows) => CanonExpr::TupleSet(
            rows.iter()
                .map(|row| row.iter().map(|item| Box::from(item.as_ref())).collect())
                .collect(),
        ),
        CompareExpr::Tuple(_)
        | CompareExpr::Concat(..)
        | CompareExpr::Capture(..)
        | CompareExpr::Lower(_)
        | CompareExpr::StripPrefix(..)
        | CompareExpr::StripSuffix(..)
        | CompareExpr::CharLen(_)
        | CompareExpr::NaturalKey(_)
        | CompareExpr::Add(..)
        | CompareExpr::Subtract(..) => CanonExpr::ConstantOpaque,
    }
}

/// Fold a `Capture` operation over its canonicalized input.
pub(super) fn finish_canon_capture(inner_canon: CanonExpr, pattern: &str) -> CanonExpr {
    match classify_capture_constancy(pattern) {
        CaptureConstancy::ConstantText(text) => CanonExpr::Text(text),
        CaptureConstancy::ConstantOpaque => CanonExpr::ConstantOpaque,
        CaptureConstancy::Dynamic => {
            if matches!(inner_canon, CanonExpr::Text(_) | CanonExpr::ConstantOpaque) {
                CanonExpr::ConstantOpaque
            } else {
                CanonExpr::Capture(Box::new(inner_canon), Box::from(pattern))
            }
        }
    }
}

/// Fold a `Lower` operation over its canonicalized input.
pub(super) fn finish_canon_lower(mut inner_canon: CanonExpr) -> CanonExpr {
    if let CanonExpr::Text(ref mut text) = inner_canon {
        if text.is_ascii() {
            let owned = std::mem::replace(text, Box::from(""));
            let mut folded = String::from(owned);
            folded.make_ascii_lowercase();
            CanonExpr::Text(folded.into_boxed_str())
        } else {
            let mut folded = String::with_capacity(text.len());
            for ch in text.chars() {
                folded.extend(ch.to_lowercase());
            }
            CanonExpr::Text(folded.into_boxed_str())
        }
    } else {
        CanonExpr::Lower(Box::new(inner_canon))
    }
}

/// Fold a `StripPrefix` operation over its canonicalized input.
pub(super) fn finish_canon_strip_prefix(inner_canon: CanonExpr, prefix: &str) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon
        && let Some(rest) = text.as_ref().strip_prefix(prefix)
    {
        CanonExpr::Text(Box::from(rest))
    } else {
        CanonExpr::StripPrefix(Box::new(inner_canon), Box::from(prefix))
    }
}

/// Fold a `StripSuffix` operation over its canonicalized input.
pub(super) fn finish_canon_strip_suffix(inner_canon: CanonExpr, suffix: &str) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon
        && let Some(rest) = text.as_ref().strip_suffix(suffix)
    {
        CanonExpr::Text(Box::from(rest))
    } else {
        CanonExpr::StripSuffix(Box::new(inner_canon), Box::from(suffix))
    }
}

/// Fold a `CharLen` operation over its canonicalized input.
pub(super) fn finish_canon_char_len(inner_canon: CanonExpr) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon {
        let len = if text.is_ascii() {
            text.len()
        } else {
            text.bytes()
                .filter(|&byte| (byte & 0b1100_0000) != 0b1000_0000)
                .count()
        };
        CanonExpr::Number(i128::try_from(len).unwrap_or(i128::MAX))
    } else {
        CanonExpr::CharLen(Box::new(inner_canon))
    }
}
