//! Single-pass iterative ASCII first-byte mask computation for `^`-anchored regex HIRs.

use crate::direct_match::concepts::compiler_screening::types::{
    AsciiClassMask, FirstByteCont, FirstByteStep, FirstByteWalker, FirstByteWork,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    ASCII_LIMIT, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::compiler_shape::types::FirstByteMask;
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind, Look};
use ryo_language::Flag;

/// Builds a 128-bit ASCII mask from a byte class, rejecting any non-ASCII range in a single pass.
fn byte_class_ascii_mask(cb: &ClassBytes) -> AsciiClassMask {
    let mut mask = [0_u64; 2];
    for range in cb.ranges() {
        let lo = range.start();
        let hi = range.end();
        if hi >= ASCII_LIMIT {
            return AsciiClassMask::Absent;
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
    AsciiClassMask::Mask(FirstByteMask(mask))
}

/// Builds a 128-bit ASCII mask from a Unicode class, rejecting any non-ASCII range in a single pass.
fn unicode_class_ascii_mask(cu: &ClassUnicode) -> AsciiClassMask {
    let mut mask = [0_u64; 2];
    for range in cu.ranges() {
        if range.end() > '\x7f' {
            return AsciiClassMask::Absent;
        }
        let (Ok(lo), Ok(hi)) = (
            u8::try_from(u32::from(range.start())),
            u8::try_from(u32::from(range.end())),
        ) else {
            return AsciiClassMask::Absent;
        };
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
    AsciiClassMask::Mask(FirstByteMask(mask))
}

/// Evaluates one HIR node, pushing any continuations onto `walker.stack`.
fn eval_first_byte_node<'a>(mut walker: FirstByteWalker<'a>, hir: &'a Hir) -> FirstByteWalker<'a> {
    let empty_nullable = FirstByteWork::Return {
        mask: FirstByteMask([0, 0]),
        nullable: Flag::Raised,
    };
    match hir.kind() {
        HirKind::Empty => walker.work = empty_nullable,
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
                walker.work = empty_nullable;
            } else {
                walker.unbounded = Flag::Raised;
            }
        }
        HirKind::Literal(lit) => match lit.0.first().copied() {
            Some(byte) if byte < ASCII_LIMIT => {
                let mut mask = [0_u64; 2];
                if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
                    *word |= 1_u64 << (byte & WORD_MASK);
                }
                walker.work = FirstByteWork::Return {
                    mask: FirstByteMask(mask),
                    nullable: Flag::Lowered,
                };
            }
            _ => walker.unbounded = Flag::Raised,
        },
        HirKind::Class(Class::Bytes(cb)) => match byte_class_ascii_mask(cb) {
            AsciiClassMask::Mask(mask) => {
                walker.work = FirstByteWork::Return {
                    mask,
                    nullable: Flag::Lowered,
                };
            }
            AsciiClassMask::Absent => walker.unbounded = Flag::Raised,
        },
        HirKind::Class(Class::Unicode(cu)) => match unicode_class_ascii_mask(cu) {
            AsciiClassMask::Mask(mask) => {
                walker.work = FirstByteWork::Return {
                    mask,
                    nullable: Flag::Lowered,
                };
            }
            AsciiClassMask::Absent => walker.unbounded = Flag::Raised,
        },
        HirKind::Capture(cap) => walker.work = FirstByteWork::Eval(&cap.sub),
        HirKind::Repetition(rep) => {
            if rep.min == 0 {
                walker.stack.push(FirstByteCont::ForceNullable);
            }
            walker.work = FirstByteWork::Eval(&rep.sub);
        }
        HirKind::Concat(parts) => match parts.split_first() {
            Some((first, rest)) => {
                if !rest.is_empty() {
                    walker.stack.push(FirstByteCont::Concat {
                        rest,
                        mask: FirstByteMask([0, 0]),
                    });
                }
                walker.work = FirstByteWork::Eval(first);
            }
            None => walker.work = empty_nullable,
        },
        HirKind::Alternation(alts) => match alts.split_first() {
            Some((first, rest)) => {
                if !rest.is_empty() {
                    walker.stack.push(FirstByteCont::Alt {
                        rest,
                        mask: FirstByteMask([0, 0]),
                        nullable: Flag::Lowered,
                    });
                }
                walker.work = FirstByteWork::Eval(first);
            }
            None => walker.unbounded = Flag::Raised,
        },
    }
    walker
}

/// Applies one continuation frame to the `FirstByteWork::Return` stored in `walker.work`.
fn apply_first_byte_cont<'a>(
    mut walker: FirstByteWalker<'a>,
    cont: FirstByteCont<'a>,
) -> FirstByteWalker<'a> {
    let FirstByteWork::Return {
        mask: ret_mask,
        nullable: ret_nullable,
    } = walker.work
    else {
        return walker;
    };
    walker.work = match cont {
        FirstByteCont::ForceNullable => FirstByteWork::Return {
            mask: ret_mask,
            nullable: Flag::Raised,
        },
        FirstByteCont::Concat {
            rest,
            mask: mut acc,
        } => {
            acc.0[0] |= ret_mask.0[0];
            acc.0[1] |= ret_mask.0[1];
            if ret_nullable == Flag::Lowered {
                FirstByteWork::Return {
                    mask: acc,
                    nullable: Flag::Lowered,
                }
            } else if let Some((next, tail)) = rest.split_first() {
                walker.stack.push(FirstByteCont::Concat {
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
            acc.0[0] |= ret_mask.0[0];
            acc.0[1] |= ret_mask.0[1];
            if ret_nullable == Flag::Raised {
                acc_null = Flag::Raised;
            }
            if let Some((next, tail)) = rest.split_first() {
                walker.stack.push(FirstByteCont::Alt {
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
    };
    walker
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
    let mut stack: Vec<FirstByteCont<'_>> = Vec::with_capacity(16);
    if !tail.is_empty() {
        stack.push(FirstByteCont::Concat {
            rest: tail,
            mask: FirstByteMask([0, 0]),
        });
    }
    let mut walker = FirstByteWalker {
        stack,
        work: FirstByteWork::Eval(first_part),
        unbounded: Flag::Lowered,
    };
    let step = loop {
        match walker.work {
            FirstByteWork::Eval(node) => {
                walker = eval_first_byte_node(walker, node);
                if walker.unbounded == Flag::Raised {
                    break FirstByteStep::Unbounded;
                }
            }
            FirstByteWork::Return { mask, nullable } => {
                let Some(cont) = walker.stack.pop() else {
                    break FirstByteStep::Exact { mask, nullable };
                };
                walker = apply_first_byte_cont(walker, cont);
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
