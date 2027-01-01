//! Iterative `regex-syntax` HIR capture-constancy analysis.

use super::super::constants::MAX_CONST_EXPAND_BYTES;
use super::super::schema::{HirBytePool, HirByteSlice, HirPoolSpan, PlanCanonText, PlanTextSlice};
use super::super::types::{CaptureConstancy, HirConstEval, HirEvalStack, HirEvalWork};
use regex_syntax::hir::{Class, Hir, HirKind, Repetition};
use ryo_relations::table::types::Count;

/// Search a regex HIR for explicit capture group 1, falling back to the root HIR if absent.
fn select_capture_target(hir: &Hir) -> &Hir {
    let mut stack = vec![hir];
    while let Some(cur) = stack.pop() {
        match cur.kind() {
            HirKind::Capture(cap) => {
                if cap.index == 1_u32 {
                    return &cap.sub;
                }
                stack.push(&cap.sub);
            }
            HirKind::Repetition(rep) => stack.push(&rep.sub),
            HirKind::Concat(subs) | HirKind::Alternation(subs) => {
                stack.extend(subs.iter().rev());
            }
            HirKind::Empty | HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => {}
        }
    }
    hir
}

impl HirEvalStack {
    /// Intern one constant byte slice into `self.pool`.
    fn intern_bytes(&mut self, bytes: HirByteSlice<'_>) -> HirConstEval {
        if bytes.0.is_empty() {
            return HirConstEval::Exact(HirPoolSpan {
                start: Count::ZERO,
                len: Count::ZERO,
            });
        }
        if bytes.0.len() > MAX_CONST_EXPAND_BYTES {
            return HirConstEval::FixedOversized;
        }
        let start = Count(self.pool.0.len());
        self.pool.0.extend_from_slice(bytes.0);
        HirConstEval::Exact(HirPoolSpan {
            start,
            len: Count(bytes.0.len()),
        })
    }

    /// Evaluate one leaf HIR node onto `self.values`.
    fn evaluate_leaf(&mut self, hir: &Hir) {
        let val = match hir.kind() {
            HirKind::Empty | HirKind::Look(_) => HirConstEval::Exact(HirPoolSpan {
                start: Count::ZERO,
                len: Count::ZERO,
            }),
            HirKind::Literal(lit) => self.intern_bytes(HirByteSlice(lit.0.as_ref())),
            HirKind::Class(Class::Unicode(unicode)) => {
                let ranges = unicode.ranges();
                match ranges.first() {
                    None => HirConstEval::Unmatchable,
                    Some(only) if ranges.len() == 1_usize && only.start() == only.end() => {
                        let mut utf8 = [0_u8; 4];
                        let encoded = only.start().encode_utf8(&mut utf8);
                        self.intern_bytes(HirByteSlice(encoded.as_bytes()))
                    }
                    Some(_) => HirConstEval::Dynamic,
                }
            }
            HirKind::Class(Class::Bytes(bytes)) => {
                let ranges = bytes.ranges();
                match ranges.first() {
                    None => HirConstEval::Unmatchable,
                    Some(only) if ranges.len() == 1_usize && only.start() == only.end() => {
                        self.intern_bytes(HirByteSlice(&[only.start()][..]))
                    }
                    Some(_) => HirConstEval::Dynamic,
                }
            }
            HirKind::Capture(_)
            | HirKind::Concat(_)
            | HirKind::Alternation(_)
            | HirKind::Repetition(_) => HirConstEval::Dynamic,
        };
        self.values.push(val);
    }

    /// Combine `count` concatenated HIR evaluation results on `self`.
    fn combine_concat(&mut self, count: Count) {
        let start = self.values.len().saturating_sub(count.0);
        let pool_start = self.pool.0.len();
        let mut total_len = 0_usize;
        let mut saw_unmatchable = 0_u8;
        let mut saw_dynamic = 0_u8;
        let mut saw_oversized = 0_u8;
        for item in self.values.drain(start..) {
            match item {
                HirConstEval::Unmatchable => saw_unmatchable = 1_u8,
                HirConstEval::Dynamic => saw_dynamic = 1_u8,
                HirConstEval::FixedOversized => saw_oversized = 1_u8,
                HirConstEval::Exact(span) => {
                    if saw_unmatchable == 0_u8 && saw_dynamic == 0_u8 && saw_oversized == 0_u8 {
                        let next_len = total_len.saturating_add(span.len.0);
                        if next_len > MAX_CONST_EXPAND_BYTES {
                            saw_oversized = 1_u8;
                        } else if span.len.0 > 0_usize {
                            let end = span.start.0.saturating_add(span.len.0);
                            self.pool.0.extend_from_within(span.start.0..end);
                            total_len = next_len;
                        } else {
                            // Empty span contributes zero bytes.
                        }
                    }
                }
            }
        }
        let combined = if saw_unmatchable != 0_u8 {
            HirConstEval::Unmatchable
        } else if saw_dynamic != 0_u8 {
            HirConstEval::Dynamic
        } else if saw_oversized != 0_u8 {
            HirConstEval::FixedOversized
        } else if total_len == 0_usize {
            HirConstEval::Exact(HirPoolSpan {
                start: Count::ZERO,
                len: Count::ZERO,
            })
        } else {
            HirConstEval::Exact(HirPoolSpan {
                start: Count(pool_start),
                len: Count(total_len),
            })
        };
        self.values.push(combined);
    }

    /// Combine `count` alternation HIR evaluation results on `self`.
    fn combine_alternation(&mut self, count: Count) {
        let start = self.values.len().saturating_sub(count.0);
        let mut chosen = HirConstEval::Unmatchable;
        for item in self.values.drain(start..) {
            if chosen == HirConstEval::Dynamic {
                continue;
            }
            match item {
                HirConstEval::Unmatchable => {}
                HirConstEval::Dynamic | HirConstEval::FixedOversized => {
                    chosen = HirConstEval::Dynamic;
                }
                HirConstEval::Exact(span) => match chosen {
                    HirConstEval::Unmatchable => chosen = HirConstEval::Exact(span),
                    HirConstEval::Exact(prev)
                        if self
                            .pool
                            .0
                            .get(prev.start.0..prev.start.0.saturating_add(prev.len.0))
                            == self
                                .pool
                                .0
                                .get(span.start.0..span.start.0.saturating_add(span.len.0)) => {}
                    HirConstEval::Exact(_)
                    | HirConstEval::Dynamic
                    | HirConstEval::FixedOversized => {
                        chosen = HirConstEval::Dynamic;
                    }
                },
            }
        }
        self.values.push(chosen);
    }

    /// Combine a repetition HIR evaluation result on `self`.
    fn combine_repetition(&mut self, rep: &Repetition) {
        let Some(sub_val) = self.values.pop() else {
            return;
        };
        let combined = match sub_val {
            HirConstEval::Unmatchable => {
                if rep.min == 0_u32 {
                    HirConstEval::Exact(HirPoolSpan {
                        start: Count::ZERO,
                        len: Count::ZERO,
                    })
                } else {
                    HirConstEval::Unmatchable
                }
            }
            HirConstEval::Dynamic => HirConstEval::Dynamic,
            HirConstEval::FixedOversized => {
                if rep.max == Some(rep.min) {
                    HirConstEval::FixedOversized
                } else {
                    HirConstEval::Dynamic
                }
            }
            HirConstEval::Exact(span) => {
                if span.len.0 == 0_usize {
                    HirConstEval::Exact(HirPoolSpan {
                        start: Count::ZERO,
                        len: Count::ZERO,
                    })
                } else if rep.max != Some(rep.min) {
                    HirConstEval::Dynamic
                } else if let Ok(count) = usize::try_from(rep.min) {
                    let expanded_len = span.len.0.saturating_mul(count);
                    if expanded_len > MAX_CONST_EXPAND_BYTES {
                        HirConstEval::FixedOversized
                    } else {
                        let pool_start = self.pool.0.len();
                        let src_end = span.start.0.saturating_add(span.len.0);
                        for _ in 0_usize..count {
                            self.pool.0.extend_from_within(span.start.0..src_end);
                        }
                        HirConstEval::Exact(HirPoolSpan {
                            start: Count(pool_start),
                            len: Count(expanded_len),
                        })
                    }
                } else {
                    HirConstEval::FixedOversized
                }
            }
        };
        self.values.push(combined);
    }
}

/// Classify whether regex `pattern`'s capture group 1 (or whole match) produces a constant string.
pub(super) fn classify_capture_constancy(pattern: PlanTextSlice<'_>) -> CaptureConstancy {
    let Ok(hir) = regex_syntax::parse(pattern.0) else {
        return CaptureConstancy::ConstantOpaque;
    };
    let target = select_capture_target(&hir);
    let mut work = vec![HirEvalWork::Visit(target)];
    let mut eval = HirEvalStack {
        values: Vec::with_capacity(8_usize),
        pool: HirBytePool(Vec::with_capacity(64_usize)),
    };
    while let Some(step) = work.pop() {
        match step {
            HirEvalWork::Visit(cur) => match cur.kind() {
                HirKind::Empty | HirKind::Look(_) | HirKind::Literal(_) | HirKind::Class(_) => {
                    eval.evaluate_leaf(cur);
                }
                HirKind::Capture(cap) => work.push(HirEvalWork::Visit(&cap.sub)),
                HirKind::Concat(subs) => {
                    work.push(HirEvalWork::FinishConcat(Count(subs.len())));
                    work.extend(subs.iter().rev().map(HirEvalWork::Visit));
                }
                HirKind::Alternation(subs) => {
                    work.push(HirEvalWork::FinishAlternation(Count(subs.len())));
                    work.extend(subs.iter().rev().map(HirEvalWork::Visit));
                }
                HirKind::Repetition(rep) => {
                    if rep.min == 0_u32 && rep.max == Some(0_u32) {
                        eval.values.push(HirConstEval::Exact(HirPoolSpan {
                            start: Count::ZERO,
                            len: Count::ZERO,
                        }));
                    } else {
                        work.push(HirEvalWork::FinishRepetition(rep));
                        work.push(HirEvalWork::Visit(&rep.sub));
                    }
                }
            },
            HirEvalWork::FinishConcat(count) => eval.combine_concat(count),
            HirEvalWork::FinishAlternation(count) => eval.combine_alternation(count),
            HirEvalWork::FinishRepetition(rep) => eval.combine_repetition(rep),
        }
    }
    let outcome = match eval.values.pop() {
        Some(found) => found,
        None => HirConstEval::Dynamic,
    };
    match outcome {
        HirConstEval::Dynamic => CaptureConstancy::Dynamic,
        HirConstEval::Unmatchable | HirConstEval::FixedOversized => {
            CaptureConstancy::ConstantOpaque
        }
        HirConstEval::Exact(span) => {
            let end = span.start.0.saturating_add(span.len.0);
            let slice = match eval.pool.0.get(span.start.0..end) {
                Some(bytes) => bytes,
                None => &[],
            };
            match std::str::from_utf8(slice) {
                Ok(text) => CaptureConstancy::ConstantText(PlanCanonText(Box::from(text))),
                Err(_) => CaptureConstancy::ConstantOpaque,
            }
        }
    }
}
