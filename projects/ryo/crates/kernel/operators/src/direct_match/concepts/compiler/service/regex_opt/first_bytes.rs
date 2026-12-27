//! Single-pass iterative ASCII first-byte mask computation for `^`-anchored regex HIRs.

use super::super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::super::types::{FirstByteMask, FirstByteStep};
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind, Look};
use ryo_language::Flag;

/// Continuation frame for iterative first-byte HIR evaluation.
#[derive(Clone, Copy)]
enum FirstByteCont<'a> {
    /// Forces the returned sub-expression result to be nullable (`rep.min == 0`).
    ForceNullable,
    /// Pending concatenation tail with accumulated first-byte mask so far.
    Concat {
        /// Remaining concatenation siblings to inspect if the current child is nullable.
        rest: &'a [Hir],
        /// Union of first-byte masks from earlier nullable siblings.
        mask: [u64; 2],
    },
    /// Pending alternation tail with accumulated first-byte mask and nullability.
    Alt {
        /// Remaining alternation branches to evaluate.
        rest: &'a [Hir],
        /// Union of first-byte masks from completed branches.
        mask: [u64; 2],
        /// Raised if any completed branch was nullable.
        nullable: Flag,
    },
}

/// Current state machine transition for iterative first-byte evaluation.
enum FirstByteWork<'a> {
    /// Evaluate the HIR node `hir`.
    Eval(&'a Hir),
    /// Return an exact ASCII first-byte mask and nullability to the top continuation.
    Return {
        /// Exact ASCII first-byte mask.
        mask: [u64; 2],
        /// Whether the sub-expression can match empty.
        nullable: Flag,
    },
}

/// Result of stepping the iterative first-byte walker one transition.
enum FirstByteTransition<'a> {
    /// Continue with the next work item.
    Next(FirstByteWork<'a>),
    /// Bail out immediately because arbitrary bytes may start the expression.
    Unbounded,
}

/// Returned ASCII first-byte mask and nullability pair passed into a continuation frame.
#[derive(Clone, Copy)]
struct FirstByteReturn {
    /// Allowed ASCII starting bytes.
    mask: [u64; 2],
    /// Whether the evaluated subexpression can match the empty string.
    nullable: Flag,
}

/// Extracted pure-ASCII character class mask.
enum PureAsciiMask {
    /// Class contains a non-ASCII byte/scalar.
    NonAscii,
    /// Pure-ASCII 128-bit mask.
    Mask([u64; 2]),
}

/// Builds a 128-bit ASCII mask from a byte class, rejecting any non-ASCII range in a single pass.
fn byte_class_ascii_mask(cb: &ClassBytes) -> PureAsciiMask {
    let mut mask = [0_u64; 2];
    for range in cb.ranges() {
        let lo = range.start();
        let hi = range.end();
        if hi >= ASCII_LIMIT {
            return PureAsciiMask::NonAscii;
        }
        if lo < 64 {
            let hi0 = hi.min(63);
            let width = u32::from(hi0 - lo) + 1;
            mask[0] |= (u64::MAX >> (64 - width)) << u32::from(lo);
        }
        if hi >= 64 {
            let lo1 = lo.saturating_sub(64);
            let hi1 = hi - 64;
            let width = u32::from(hi1 - lo1) + 1;
            mask[1] |= (u64::MAX >> (64 - width)) << u32::from(lo1);
        }
    }
    PureAsciiMask::Mask(mask)
}

/// Builds a 128-bit ASCII mask from a Unicode class, rejecting any non-ASCII range in a single pass.
fn unicode_class_ascii_mask(cu: &ClassUnicode) -> PureAsciiMask {
    let mut mask = [0_u64; 2];
    for range in cu.ranges() {
        if range.end() > '\x7f' {
            return PureAsciiMask::NonAscii;
        }
        let lo = u8::try_from(u32::from(range.start())).unwrap_or(0);
        let hi = u8::try_from(u32::from(range.end())).unwrap_or(127);
        if lo < 64 {
            let hi0 = hi.min(63);
            let width = u32::from(hi0 - lo) + 1;
            mask[0] |= (u64::MAX >> (64 - width)) << u32::from(lo);
        }
        if hi >= 64 {
            let lo1 = lo.saturating_sub(64);
            let hi1 = hi - 64;
            let width = u32::from(hi1 - lo1) + 1;
            mask[1] |= (u64::MAX >> (64 - width)) << u32::from(lo1);
        }
    }
    PureAsciiMask::Mask(mask)
}

/// Single-pass iterative first-byte evaluator owning its continuation stack.
struct FirstByteWalker<'a> {
    /// Continuation frames for pending concatenation, alternation, and nullable repetitions.
    stack: Vec<FirstByteCont<'a>>,
}

impl<'a> FirstByteWalker<'a> {
    /// Evaluates one HIR node, pushing any continuations onto `self.stack`.
    fn eval_node(&mut self, hir: &'a Hir) -> FirstByteTransition<'a> {
        match hir.kind() {
            HirKind::Empty => FirstByteTransition::Next(FirstByteWork::Return {
                mask: [0, 0],
                nullable: Flag::Raised,
            }),
            HirKind::Look(look) => {
                if matches!(
                    look,
                    Look::Start
                        | Look::StartLF
                        | Look::StartCRLF
                        | Look::WordAscii
                        | Look::WordAsciiNegate
                        | Look::WordUnicode
                        | Look::WordUnicodeNegate
                        | Look::WordStartAscii
                        | Look::WordStartUnicode
                        | Look::WordStartHalfAscii
                        | Look::WordStartHalfUnicode
                ) {
                    FirstByteTransition::Next(FirstByteWork::Return {
                        mask: [0, 0],
                        nullable: Flag::Raised,
                    })
                } else {
                    FirstByteTransition::Unbounded
                }
            }
            HirKind::Literal(lit) => match lit.0.first().copied() {
                Some(byte) if byte < ASCII_LIMIT => {
                    let mut mask = [0_u64; 2];
                    if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
                        *word |= 1_u64 << (byte & WORD_MASK);
                    }
                    FirstByteTransition::Next(FirstByteWork::Return {
                        mask,
                        nullable: Flag::Lowered,
                    })
                }
                _ => FirstByteTransition::Unbounded,
            },
            HirKind::Class(Class::Bytes(cb)) => match byte_class_ascii_mask(cb) {
                PureAsciiMask::Mask(mask) => FirstByteTransition::Next(FirstByteWork::Return {
                    mask,
                    nullable: Flag::Lowered,
                }),
                PureAsciiMask::NonAscii => FirstByteTransition::Unbounded,
            },
            HirKind::Class(Class::Unicode(cu)) => match unicode_class_ascii_mask(cu) {
                PureAsciiMask::Mask(mask) => FirstByteTransition::Next(FirstByteWork::Return {
                    mask,
                    nullable: Flag::Lowered,
                }),
                PureAsciiMask::NonAscii => FirstByteTransition::Unbounded,
            },
            HirKind::Capture(cap) => FirstByteTransition::Next(FirstByteWork::Eval(&cap.sub)),
            HirKind::Repetition(rep) => {
                if rep.min == 0 {
                    self.stack.push(FirstByteCont::ForceNullable);
                }
                FirstByteTransition::Next(FirstByteWork::Eval(&rep.sub))
            }
            HirKind::Concat(parts) => {
                if let Some((first, rest)) = parts.split_first() {
                    if !rest.is_empty() {
                        self.stack
                            .push(FirstByteCont::Concat { rest, mask: [0, 0] });
                    }
                    FirstByteTransition::Next(FirstByteWork::Eval(first))
                } else {
                    FirstByteTransition::Next(FirstByteWork::Return {
                        mask: [0, 0],
                        nullable: Flag::Raised,
                    })
                }
            }
            HirKind::Alternation(alts) => {
                if let Some((first, rest)) = alts.split_first() {
                    if !rest.is_empty() {
                        self.stack.push(FirstByteCont::Alt {
                            rest,
                            mask: [0, 0],
                            nullable: Flag::Lowered,
                        });
                    }
                    FirstByteTransition::Next(FirstByteWork::Eval(first))
                } else {
                    FirstByteTransition::Unbounded
                }
            }
        }
    }

    /// Applies one continuation frame to a returned `(mask, nullable)` pair.
    fn apply_cont(&mut self, cont: FirstByteCont<'a>, ret: FirstByteReturn) -> FirstByteWork<'a> {
        match cont {
            FirstByteCont::ForceNullable => FirstByteWork::Return {
                mask: ret.mask,
                nullable: Flag::Raised,
            },
            FirstByteCont::Concat {
                rest,
                mask: mut acc,
            } => {
                acc[0] |= ret.mask[0];
                acc[1] |= ret.mask[1];
                if ret.nullable == Flag::Lowered {
                    FirstByteWork::Return {
                        mask: acc,
                        nullable: Flag::Lowered,
                    }
                } else if let Some((next, tail)) = rest.split_first() {
                    self.stack.push(FirstByteCont::Concat {
                        rest: tail,
                        mask: acc,
                    });
                    FirstByteWork::Eval(next)
                } else {
                    FirstByteWork::Return {
                        mask: acc,
                        nullable: Flag::Raised,
                    }
                }
            }
            FirstByteCont::Alt {
                rest,
                mask: mut acc,
                nullable: mut acc_null,
            } => {
                acc[0] |= ret.mask[0];
                acc[1] |= ret.mask[1];
                if ret.nullable == Flag::Raised {
                    acc_null = Flag::Raised;
                }
                if let Some((next, tail)) = rest.split_first() {
                    self.stack.push(FirstByteCont::Alt {
                        rest: tail,
                        mask: acc,
                        nullable: acc_null,
                    });
                    FirstByteWork::Eval(next)
                } else {
                    FirstByteWork::Return {
                        mask: acc,
                        nullable: acc_null,
                    }
                }
            }
        }
    }
}

/// Computes the allowed ASCII first-byte mask for a `^`-anchored HIR expression in a single pass.
pub(super) fn anchored_first_bytes_hir(hir: &Hir) -> FirstByteMask {
    let HirKind::Concat(parts) = hir.kind() else {
        return FirstByteMask([u64::MAX; 2]);
    };
    let Some((lead, rest)) = parts.split_first() else {
        return FirstByteMask([u64::MAX; 2]);
    };
    if !matches!(lead.kind(), HirKind::Look(Look::Start)) {
        return FirstByteMask([u64::MAX; 2]);
    }
    let Some((first_part, tail)) = rest.split_first() else {
        return FirstByteMask([u64::MAX; 2]);
    };
    let mut walker = FirstByteWalker {
        stack: Vec::with_capacity(16),
    };
    if !tail.is_empty() {
        walker.stack.push(FirstByteCont::Concat {
            rest: tail,
            mask: [0, 0],
        });
    }
    let mut current = FirstByteWork::Eval(first_part);
    let step = loop {
        match current {
            FirstByteWork::Eval(node) => match walker.eval_node(node) {
                FirstByteTransition::Next(next) => current = next,
                FirstByteTransition::Unbounded => break FirstByteStep::Unbounded,
            },
            FirstByteWork::Return { mask, nullable } => {
                let Some(cont) = walker.stack.pop() else {
                    break FirstByteStep::Exact {
                        mask: FirstByteMask(mask),
                        nullable,
                    };
                };
                current = walker.apply_cont(cont, FirstByteReturn { mask, nullable });
            }
        }
    };
    match step {
        FirstByteStep::Exact {
            mask,
            nullable: Flag::Lowered,
        } => mask,
        FirstByteStep::Exact {
            nullable: Flag::Raised,
            ..
        }
        | FirstByteStep::Unbounded => FirstByteMask([u64::MAX; 2]),
    }
}
