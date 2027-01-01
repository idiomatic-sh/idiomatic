//! Algebraic folding primitives for canonical `CompareExpr` normalization.

use super::super::super::super::types::{CompareCellType, CompareColumnRef, CompareExpr};
use super::super::schema::{
    CanonCellType, CanonExpr, LinearCoeff, LinearTerm, PlanCanonText, PlanTextBuf, PlanTextSlice,
};
use super::super::types::{CaptureConstancy, ConcatFolder, LinearAcc, TextRunState};
use super::regex_hir;
use std::collections::BTreeMap;
use std::mem;

/// Convert a leaf `CompareExpr` into a `CanonExpr`.
pub(super) fn canonicalize_leaf(expr: &CompareExpr) -> CanonExpr {
    match expr {
        CompareExpr::Column(CompareColumnRef {
            binding,
            column,
            cell_type,
        }) => {
            let cell = match cell_type {
                CompareCellType::Text => CanonCellType::Text,
                CompareCellType::Number => CanonCellType::Number,
                CompareCellType::File => CanonCellType::File,
                CompareCellType::Span => CanonCellType::Span,
                CompareCellType::Witness => CanonCellType::Witness,
            };
            CanonExpr::Column(*binding, *column, cell)
        }
        CompareExpr::Text(word) => CanonExpr::Text(PlanCanonText(Box::from(word.as_ref()))),
        CompareExpr::Number(num) => CanonExpr::Number(LinearCoeff(i128::from(i64::from(*num)))),
        CompareExpr::TextSet(items) => CanonExpr::TextSet(
            items
                .iter()
                .map(|item| PlanCanonText(Box::from(item.as_ref())))
                .collect(),
        ),
        CompareExpr::NumberSet(items) => CanonExpr::NumberSet(items.clone()),
        CompareExpr::TupleSet(rows) => CanonExpr::TupleSet(
            rows.iter()
                .map(|row| {
                    row.iter()
                        .map(|item| PlanCanonText(Box::from(item.as_ref())))
                        .collect()
                })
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

impl LinearAcc {
    /// Accumulate one `(term, delta)` coefficient into `self.coeff_map`.
    fn add_term(&mut self, term: CanonExpr, delta: LinearCoeff) {
        if delta.0 == 0_i128 {
            return;
        }
        if let Some(val) = self.coeff_map.get_mut(&term) {
            val.0 = val.0.saturating_add(delta.0);
        } else {
            self.coeff_map.extend([(term, delta)]);
        }
    }

    /// Fold one canonical operand into `self` scaled by `sign`.
    fn add_side(&mut self, mut canon: CanonExpr, sign: LinearCoeff) {
        if let CanonExpr::Number(val) = canon {
            self.offset.0 = self.offset.0.saturating_add(sign.0 * val.0);
        } else if let CanonExpr::Linear {
            constant,
            ref mut terms,
        } = canon
        {
            self.offset.0 = self.offset.0.saturating_add(sign.0 * constant.0);
            let moved_terms = mem::take(terms);
            for mut entry in moved_terms {
                let term = mem::replace(&mut entry.term, CanonExpr::ConstantOpaque);
                self.add_term(term, LinearCoeff(sign.0 * entry.coeff.0));
            }
        } else {
            self.add_term(canon, sign);
        }
    }
}

/// Combine two canonical operands as `lhs + sign * rhs`.
pub(super) fn combine_linear(lhs: CanonExpr, rhs: CanonExpr, sign: LinearCoeff) -> CanonExpr {
    let mut acc = LinearAcc {
        offset: LinearCoeff(0_i128),
        coeff_map: BTreeMap::new(),
    };
    acc.add_side(lhs, LinearCoeff(1_i128));
    acc.add_side(rhs, sign);
    let mut non_zero: Vec<LinearTerm> = acc
        .coeff_map
        .into_iter()
        .filter(|(_, coeff)| coeff.0 != 0_i128)
        .map(|(term, coeff)| LinearTerm { term, coeff })
        .collect();
    if non_zero.is_empty() {
        return CanonExpr::Number(acc.offset);
    }
    if acc.offset.0 == 0_i128
        && non_zero.len() == 1_usize
        && let Some(mut only) = non_zero.pop()
    {
        if only.coeff.0 == 1_i128 {
            return mem::replace(&mut only.term, CanonExpr::ConstantOpaque);
        }
        return CanonExpr::Linear {
            constant: LinearCoeff(0_i128),
            terms: vec![only],
        };
    }
    CanonExpr::Linear {
        constant: acc.offset,
        terms: non_zero,
    }
}

impl ConcatFolder {
    /// Push one part onto `self`, coalescing adjacent text literals.
    fn push_part(&mut self, part: CanonExpr) {
        if let CanonExpr::Text(text) = &part {
            self.text_buf.0.push_str(text.0.as_ref());
            self.text_run = TextRunState::Pending;
        } else {
            if self.text_run == TextRunState::Pending {
                self.folded.push(CanonExpr::Text(PlanCanonText(Box::from(
                    self.text_buf.0.as_str(),
                ))));
                self.text_buf.0.clear();
                self.text_buf.0.shrink_to(256_usize);
                self.text_run = TextRunState::Empty;
            }
            self.folded.push(part);
        }
    }

    /// Flatten one concatenation side into `self`.
    fn push_side(&mut self, mut side: CanonExpr) {
        if let CanonExpr::Concat(ref mut sub) = side {
            let moved = mem::take(sub);
            self.folded.reserve(moved.len());
            for part in moved {
                self.push_part(part);
            }
        } else {
            self.push_part(side);
        }
    }
}

/// Flatten and constant-fold a binary concatenation.
pub(super) fn fold_concat(lhs: CanonExpr, rhs: CanonExpr) -> CanonExpr {
    let mut folder = ConcatFolder {
        folded: Vec::with_capacity(2_usize),
        text_buf: PlanTextBuf(String::with_capacity(16_usize)),
        text_run: TextRunState::Empty,
    };
    folder.push_side(lhs);
    folder.push_side(rhs);
    if folder.text_run == TextRunState::Pending {
        folder.folded.push(CanonExpr::Text(PlanCanonText(Box::from(
            folder.text_buf.0.as_str(),
        ))));
    }
    if folder.folded.len() == 1_usize
        && let Some(single) = folder.folded.pop()
    {
        single
    } else {
        CanonExpr::Concat(folder.folded)
    }
}

/// Fold a `Capture` canonical expression using HIR constancy analysis.
pub(super) fn fold_capture(inner_canon: CanonExpr, pattern: PlanTextSlice<'_>) -> CanonExpr {
    match regex_hir::classify_capture_constancy(pattern) {
        CaptureConstancy::ConstantText(text) => CanonExpr::Text(text),
        CaptureConstancy::ConstantOpaque => CanonExpr::ConstantOpaque,
        CaptureConstancy::Dynamic => {
            if matches!(inner_canon, CanonExpr::Text(_) | CanonExpr::ConstantOpaque) {
                CanonExpr::ConstantOpaque
            } else {
                CanonExpr::Capture(Box::new(inner_canon), PlanCanonText(Box::from(pattern.0)))
            }
        }
    }
}

/// Fold a `Lower` canonical expression.
pub(super) fn fold_lower(inner_canon: CanonExpr) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon {
        let mut folded = String::with_capacity(text.0.len());
        if text.0.is_ascii() {
            for byte in text.0.bytes() {
                folded.push(char::from(byte.to_ascii_lowercase()));
            }
        } else {
            for ch in text.0.chars() {
                folded.extend(ch.to_lowercase());
            }
        }
        CanonExpr::Text(PlanCanonText(folded.into_boxed_str()))
    } else {
        CanonExpr::Lower(Box::new(inner_canon))
    }
}

/// Fold a `StripPrefix` canonical expression.
pub(super) fn fold_strip_prefix(inner_canon: CanonExpr, prefix: PlanTextSlice<'_>) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon
        && let Some(rest) = text.0.as_ref().strip_prefix(prefix.0)
    {
        CanonExpr::Text(PlanCanonText(Box::from(rest)))
    } else {
        CanonExpr::StripPrefix(Box::new(inner_canon), PlanCanonText(Box::from(prefix.0)))
    }
}

/// Fold a `StripSuffix` canonical expression.
pub(super) fn fold_strip_suffix(inner_canon: CanonExpr, suffix: PlanTextSlice<'_>) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon
        && let Some(rest) = text.0.as_ref().strip_suffix(suffix.0)
    {
        CanonExpr::Text(PlanCanonText(Box::from(rest)))
    } else {
        CanonExpr::StripSuffix(Box::new(inner_canon), PlanCanonText(Box::from(suffix.0)))
    }
}

/// Fold a `CharLen` canonical expression.
pub(super) fn fold_char_len(inner_canon: CanonExpr) -> CanonExpr {
    if let CanonExpr::Text(text) = &inner_canon {
        let mut count = 0_i128;
        for &byte in text.0.as_bytes() {
            if (byte & 0b1100_0000) != 0b1000_0000 {
                count = count.saturating_add(1_i128);
            }
        }
        CanonExpr::Number(LinearCoeff(count))
    } else {
        CanonExpr::CharLen(Box::new(inner_canon))
    }
}
