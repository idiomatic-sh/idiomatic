//! Stage-2 scalar expression, comparison, regex/glob, and tuple-key compilation helpers.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompiledCompareComparison, CompiledCompareExpr, CompiledCompareMatcher,
};
use crate::direct_match::concepts::vm_ir::search::CompiledTextRegex;
use rustc_hash::FxHashSet;
use ryo_plan::compare_plan::service::regex_check::glob_to_regex_source;
use ryo_plan::compare_plan::types::{CompareComparison, CompareExpr};
use ryo_plan::pattern_plan::types::Comparison;

/// Encode a fixed-arity string tuple into a deterministic length-prefixed byte key.
pub(super) fn encode_str_tuple(items: &[&str]) -> Box<[u8]> {
    let mut buf = Vec::new();
    for item in items {
        let len = u32::try_from(item.len()).unwrap_or(u32::MAX);
        buf.push(0x01_u8);
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(item.as_bytes());
    }
    buf.into_boxed_slice()
}

/// Compile one capture regex pattern at pack compile time.
fn compile_capture_regex(pattern: &str) -> Result<Box<CompiledTextRegex>, CompareCompileError> {
    let compiled = CompiledTextRegex::new(pattern)
        .ok()
        .ok_or(CompareCompileError::InvalidRegex)?;
    Ok(Box::new(compiled))
}

/// Post-order stack frame for iterative `compile_expr` (zero call-stack recursion).
enum CompileExprFrame<'a> {
    /// Compile `expr` and push onto the result stack.
    Compile(&'a CompareExpr),
    /// Combine the top `count` expressions into `CompiledCompareExpr::Tuple`.
    MakeTuple(usize),
    /// Combine the top two expressions into `CompiledCompareExpr::Concat`.
    MakeConcat,
    /// Wrap the top expression in `CompiledCompareExpr::Capture`.
    MakeCapture(Box<CompiledTextRegex>),
    /// Wrap the top expression in `CompiledCompareExpr::Lower`.
    MakeLower,
    /// Wrap the top expression in `CompiledCompareExpr::StripPrefix`.
    MakeStripPrefix(&'a str),
    /// Wrap the top expression in `CompiledCompareExpr::StripSuffix`.
    MakeStripSuffix(&'a str),
    /// Wrap the top expression in `CompiledCompareExpr::CharLen`.
    MakeCharLen,
    /// Wrap the top expression in `CompiledCompareExpr::NaturalKey`.
    MakeNaturalKey,
    /// Combine the top two expressions into `CompiledCompareExpr::Add`.
    MakeAdd,
    /// Combine the top two expressions into `CompiledCompareExpr::Subtract`.
    MakeSubtract,
}

/// Apply one post-order constructor frame to the compiled expression stack `out`.
fn reduce_compile_expr_frame(
    frame: CompileExprFrame<'_>,
    out: &mut Vec<CompiledCompareExpr>,
) -> Result<(), CompareCompileError> {
    match frame {
        CompileExprFrame::Compile(_) => return Err(CompareCompileError::InvalidRegex),
        CompileExprFrame::MakeTuple(count) => {
            let base = out
                .len()
                .checked_sub(count)
                .ok_or(CompareCompileError::InvalidRegex)?;
            let items: Vec<CompiledCompareExpr> = out.drain(base..).collect();
            out.push(CompiledCompareExpr::Tuple(items.into_boxed_slice()));
        }
        CompileExprFrame::MakeConcat => {
            let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::Concat(Box::new(lhs), Box::new(rhs)));
        }
        CompileExprFrame::MakeCapture(regex) => {
            let Some(inner) = out.pop() else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::Capture(Box::new(inner), regex));
        }
        CompileExprFrame::MakeLower => {
            let Some(inner) = out.pop() else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::Lower(Box::new(inner)));
        }
        CompileExprFrame::MakeStripPrefix(affix) => {
            let Some(inner) = out.pop() else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::StripPrefix(
                Box::new(inner),
                Box::from(affix),
            ));
        }
        CompileExprFrame::MakeStripSuffix(affix) => {
            let Some(inner) = out.pop() else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::StripSuffix(
                Box::new(inner),
                Box::from(affix),
            ));
        }
        CompileExprFrame::MakeCharLen => {
            let Some(inner) = out.pop() else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::CharLen(Box::new(inner)));
        }
        CompileExprFrame::MakeNaturalKey => {
            let Some(inner) = out.pop() else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::NaturalKey(Box::new(inner)));
        }
        CompileExprFrame::MakeAdd => {
            let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::Add(Box::new(lhs), Box::new(rhs)));
        }
        CompileExprFrame::MakeSubtract => {
            let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                return Err(CompareCompileError::InvalidRegex);
            };
            out.push(CompiledCompareExpr::Subtract(Box::new(lhs), Box::new(rhs)));
        }
    }
    Ok(())
}

/// Compile a `CompareExpr` into a `CompiledCompareExpr` with precompiled regexes (iterative).
pub(super) fn compile_expr(expr: &CompareExpr) -> Result<CompiledCompareExpr, CompareCompileError> {
    let mut work = vec![CompileExprFrame::Compile(expr)];
    let mut out: Vec<CompiledCompareExpr> = Vec::with_capacity(4);
    while let Some(frame) = work.pop() {
        let CompileExprFrame::Compile(cur) = frame else {
            reduce_compile_expr_frame(frame, &mut out)?;
            continue;
        };
        match cur {
            CompareExpr::Column(col_ref) => out.push(CompiledCompareExpr::Column(*col_ref)),
            CompareExpr::Text(text) => {
                out.push(CompiledCompareExpr::Text(Box::from(text.as_ref())));
            }
            CompareExpr::Number(num) => out.push(CompiledCompareExpr::Number(i64::from(*num))),
            CompareExpr::Tuple(items) => {
                work.push(CompileExprFrame::MakeTuple(items.len()));
                work.extend(items.iter().rev().map(CompileExprFrame::Compile));
            }
            CompareExpr::Concat(lhs, rhs) => {
                work.push(CompileExprFrame::MakeConcat);
                work.push(CompileExprFrame::Compile(rhs));
                work.push(CompileExprFrame::Compile(lhs));
            }
            CompareExpr::Capture(inner, pattern) => {
                work.push(CompileExprFrame::MakeCapture(compile_capture_regex(
                    pattern.as_ref(),
                )?));
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::Lower(inner) => {
                work.push(CompileExprFrame::MakeLower);
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::StripPrefix(inner, affix) => {
                work.push(CompileExprFrame::MakeStripPrefix(affix.as_ref()));
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::StripSuffix(inner, affix) => {
                work.push(CompileExprFrame::MakeStripSuffix(affix.as_ref()));
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::CharLen(inner) => {
                work.push(CompileExprFrame::MakeCharLen);
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::NaturalKey(inner) => {
                work.push(CompileExprFrame::MakeNaturalKey);
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::Add(lhs, rhs) => {
                work.push(CompileExprFrame::MakeAdd);
                work.push(CompileExprFrame::Compile(rhs));
                work.push(CompileExprFrame::Compile(lhs));
            }
            CompareExpr::Subtract(lhs, rhs) => {
                work.push(CompileExprFrame::MakeSubtract);
                work.push(CompileExprFrame::Compile(rhs));
                work.push(CompileExprFrame::Compile(lhs));
            }
            CompareExpr::TextSet(_) | CompareExpr::NumberSet(_) | CompareExpr::TupleSet(_) => {
                return Err(CompareCompileError::InvalidRegex);
            }
        }
    }
    out.pop().ok_or(CompareCompileError::InvalidRegex)
}

/// Compile a non-empty glob alternation set into a single anchored `CompiledTextRegex`.
fn compile_glob_set_regex(
    globs: &[ryo_ryoql::query_tokens::types::WordText],
) -> Result<CompiledCompareMatcher, CompareCompileError> {
    let mut pattern_src = String::from("(?:");
    for (idx, glob) in globs.iter().enumerate() {
        if idx > 0 {
            pattern_src.push('|');
        }
        let part = glob_to_regex_source(glob.as_ref());
        pattern_src.push_str(part.as_str());
    }
    pattern_src.push(')');
    let regex = CompiledTextRegex::new(pattern_src.as_str())
        .ok()
        .ok_or(CompareCompileError::InvalidRegex)?;
    Ok(CompiledCompareMatcher::Regex(Box::new(regex)))
}

/// Compile one `CompareComparison` with precompiled regexes/globs and pre-indexed membership sets.
pub(super) fn compile_comparison(
    comp: &CompareComparison,
) -> Result<CompiledCompareComparison, CompareCompileError> {
    let left = compile_expr(&comp.left)?;
    let matcher = match comp.comparison {
        Comparison::Matches | Comparison::Excludes => {
            let CompareExpr::Text(pattern) = &comp.right else {
                return Err(CompareCompileError::InvalidRegex);
            };
            let regex = CompiledTextRegex::new(pattern.as_ref())
                .ok()
                .ok_or(CompareCompileError::InvalidRegex)?;
            CompiledCompareMatcher::Regex(Box::new(regex))
        }
        Comparison::Glob | Comparison::NotGlob => match &comp.right {
            CompareExpr::Text(glob) => {
                let pattern_src = glob_to_regex_source(glob.as_ref());
                let regex = CompiledTextRegex::new(pattern_src.as_str())
                    .ok()
                    .ok_or(CompareCompileError::InvalidRegex)?;
                CompiledCompareMatcher::Regex(Box::new(regex))
            }
            CompareExpr::TextSet(globs) if globs.is_empty() => CompiledCompareMatcher::NeverMatch,
            CompareExpr::TextSet(globs) => compile_glob_set_regex(globs)?,
            CompareExpr::Column(_)
            | CompareExpr::Number(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::Tuple(_)
            | CompareExpr::TupleSet(_)
            | CompareExpr::Concat(..)
            | CompareExpr::Capture(..)
            | CompareExpr::Lower(_)
            | CompareExpr::StripPrefix(..)
            | CompareExpr::StripSuffix(..)
            | CompareExpr::CharLen(_)
            | CompareExpr::NaturalKey(_)
            | CompareExpr::Add(..)
            | CompareExpr::Subtract(..) => return Err(CompareCompileError::InvalidRegex),
        },
        Comparison::In | Comparison::NotIn => match &comp.right {
            CompareExpr::TextSet(items) => {
                let mut set = FxHashSet::default();
                for item in items {
                    set.extend([Box::from(item.as_ref())]);
                }
                CompiledCompareMatcher::TextSet(Box::new(set))
            }
            CompareExpr::NumberSet(items) => {
                let mut set = FxHashSet::default();
                for item in items {
                    set.extend([i64::from(*item)]);
                }
                CompiledCompareMatcher::NumberSet(Box::new(set))
            }
            CompareExpr::TupleSet(rows) => {
                let mut set = FxHashSet::default();
                for row in rows {
                    let refs: Vec<&str> = row.iter().map(AsRef::as_ref).collect();
                    set.extend([encode_str_tuple(&refs)]);
                }
                CompiledCompareMatcher::TupleSet(Box::new(set))
            }
            CompareExpr::Column(_)
            | CompareExpr::Text(_)
            | CompareExpr::Number(_)
            | CompareExpr::Tuple(_)
            | CompareExpr::Concat(..)
            | CompareExpr::Capture(..)
            | CompareExpr::Lower(_)
            | CompareExpr::StripPrefix(..)
            | CompareExpr::StripSuffix(..)
            | CompareExpr::CharLen(_)
            | CompareExpr::NaturalKey(_)
            | CompareExpr::Add(..)
            | CompareExpr::Subtract(..) => return Err(CompareCompileError::InvalidRegex),
        },
        Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => CompiledCompareMatcher::Scalar(compile_expr(&comp.right)?),
    };
    Ok(CompiledCompareComparison {
        left,
        comparison: comp.comparison,
        matcher,
    })
}
