//! Compact scalar, regex, window-aggregate, and collection-item evaluation helpers.

use crate::direct_match::schema::{BoundSlot, CompiledCondition, ConditionRegex, DirectBoundNode};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, Compatibility, ExpressionKey, FloatPrecision, SyntaxItem, SyntaxItemKey,
    SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Flag, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue, Series};
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub(super) enum EvalReject {
    Undefined,
    Mismatch,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scalar<'a> {
    Number(i64),
    Bytes(Cow<'a, [u8]>),
    Expression(&'a ExpressionKey),
    Float(&'a str, &'a FloatPrecision),
}

#[derive(Clone)]
pub(super) struct FactEntry {
    pub(super) slot: Count,
    pub(super) prop: SyntaxProperty,
    pub(super) val: SyntaxValue,
}

pub(super) struct FactRow<N> {
    pub(super) bindings: Vec<BoundSlot<N>>,
    pub(super) facts: Vec<FactEntry>,
}

pub(super) struct EvalCtx<'a, N> {
    pub(super) bindings: &'a [BoundSlot<N>],
    pub(super) source: &'a [u8],
    pub(super) file: NameText<'a>,
    pub(super) line_starts: &'a [Count],
    pub(super) facts: &'a [FactEntry],
    pub(super) window: Result<i64, EvalReject>,
}

pub(super) const fn is_col(p: SyntaxProperty) -> Flag {
    if matches!(
        p,
        SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn has_win(v: &MatchValue) -> Flag {
    let hit = match v {
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..) => true,
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::CharLen(i) => has_win(i) == Flag::Raised,
        MatchValue::BitLength(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            has_win(a) == Flag::Raised || has_win(b) == Flag::Raised
        }
        _ => false,
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

pub(super) fn needs_lines(v: &MatchValue) -> Flag {
    let hit = match v {
        MatchValue::Read(
            _,
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column,
        ) => true,
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::CharLen(i) => {
            needs_lines(i) == Flag::Raised
        }
        MatchValue::BitLength(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            needs_lines(a) == Flag::Raised || needs_lines(b) == Flag::Raised
        }
        _ => false,
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

pub(super) fn ensure_lines<'a>(src: &[u8], ls: &'a mut Vec<Count>) -> &'a [Count] {
    if ls.is_empty() {
        ls.push(Count(0));
        for i in memchr::memchr_iter(b'\n', src) {
            ls.push(Count(i + 1));
        }
    }
    ls
}

fn slice_bytes(src: &[u8], st: Offset, en: Offset) -> Result<&[u8], EvalReject> {
    src.get(
        usize::try_from(st.0).map_err(|_e| EvalReject::Undefined)?
            ..usize::try_from(en.0).map_err(|_e| EvalReject::Undefined)?,
    )
    .ok_or(EvalReject::Undefined)
}

pub(super) fn eval_cond<N: Copy>(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    node_op: &impl Fn(N) -> NodeOperator,
) -> Result<(), EvalReject> {
    let (l, r) = (
        eval_val(&cond.condition.left, ctx, node_op)?,
        eval_val(&cond.condition.right, ctx, node_op)?,
    );
    match cond.condition.comparison {
        Comparison::Matches | Comparison::Excludes => {
            let (Scalar::Bytes(b), ConditionRegex::Pattern(p)) = (l, &cond.regex) else {
                return Err(EvalReject::Undefined);
            };
            if p.is_match(&b) == (cond.condition.comparison == Comparison::Matches) {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::In | Comparison::NotIn => {
            let (Scalar::Bytes(b), MatchValue::ByteSet(vs)) = (l, &cond.condition.right) else {
                return Err(EvalReject::Undefined);
            };
            if vs.iter().any(|v| v.as_ref().as_bytes() == b.as_ref())
                == (cond.condition.comparison == Comparison::In)
            {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {
            let (Scalar::Bytes(b), Scalar::Bytes(fix)) = (l, r) else {
                return Err(EvalReject::Undefined);
            };
            let hit = match cond.condition.comparison {
                Comparison::StartsWith | Comparison::NotStartsWith => b.starts_with(fix.as_ref()),
                _ => b.ends_with(fix.as_ref()),
            };
            let want = matches!(
                cond.condition.comparison,
                Comparison::StartsWith | Comparison::EndsWith
            );
            if hit == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        cmp => {
            let ord = match (&l, &r) {
                (Scalar::Expression(a), Scalar::Expression(b))
                    if Compatibility::from((*a, *b)) == Compatibility::Compatible =>
                {
                    Ordering::Equal
                }
                (
                    Scalar::Float(_, FloatPrecision::Inferred(s)),
                    Scalar::Float(b, FloatPrecision::Single),
                ) => s.as_str().cmp(*b),
                (
                    Scalar::Float(a, FloatPrecision::Single),
                    Scalar::Float(_, FloatPrecision::Inferred(s)),
                ) => (*a).cmp(s.as_str()),
                (Scalar::Float(a, _), Scalar::Float(b, _)) => a.cmp(b),
                _ => l.cmp(&r),
            };
            let ok = match cmp {
                Comparison::Equal => ord == Ordering::Equal,
                Comparison::Unequal => ord != Ordering::Equal,
                Comparison::Less => ord == Ordering::Less,
                Comparison::Greater => ord == Ordering::Greater,
                Comparison::AtMost => ord != Ordering::Greater,
                Comparison::AtLeast => ord != Ordering::Less,
                _ => false,
            };
            if ok {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
    }
}

fn eval_val<'a, N: Copy>(
    e: &'a MatchValue,
    ctx: &EvalCtx<'a, N>,
    node_op: &impl Fn(N) -> NodeOperator,
) -> Result<Scalar<'a>, EvalReject> {
    match e {
        MatchValue::Bytes(t) => Ok(Scalar::Bytes(Cow::Borrowed(t.as_ref().as_bytes()))),
        MatchValue::ByteSet(_) => Ok(Scalar::Bytes(Cow::Borrowed(&[]))),
        MatchValue::Path(_) => Err(EvalReject::Undefined),
        MatchValue::Number(n) => Ok(Scalar::Number(i64::from(*n))),
        MatchValue::Read(_, MatchProperty::File) => {
            Ok(Scalar::Bytes(Cow::Borrowed(ctx.file.0.as_bytes())))
        }
        MatchValue::Read(sl, prop) => eval_prop(
            ctx.bindings
                .iter()
                .find(|s| s.slot == *sl)
                .copied()
                .ok_or(EvalReject::Undefined)?,
            *prop,
            ctx,
            node_op,
        ),
        MatchValue::Between(l, r) => {
            let lb = ctx
                .bindings
                .iter()
                .find(|s| s.slot == *l)
                .ok_or(EvalReject::Undefined)?;
            let rb = ctx
                .bindings
                .iter()
                .find(|s| s.slot == *r)
                .ok_or(EvalReject::Undefined)?;
            Ok(Scalar::Bytes(Cow::Borrowed(slice_bytes(
                ctx.source, lb.end, rb.start,
            )?)))
        }
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..) => {
            Ok(Scalar::Number(ctx.window?))
        }
        MatchValue::BitLength(i, be) => {
            let (Scalar::Bytes(d), Scalar::Number(b64)) =
                (eval_val(i, ctx, node_op)?, eval_val(be, ctx, node_op)?)
            else {
                return Err(EvalReject::Undefined);
            };
            let base = u32::try_from(b64).map_err(|_e| EvalReject::Undefined)?;
            if !(2..=36).contains(&base) {
                return Err(EvalReject::Undefined);
            }
            let val = u128::from_str_radix(
                &std::str::from_utf8(&d)
                    .map_err(|_e| EvalReject::Undefined)?
                    .replace('_', ""),
                base,
            )
            .map_err(|_e| EvalReject::Undefined)?;
            Ok(Scalar::Number(i64::from(val.bit_width())))
        }
        MatchValue::CharLen(i) => {
            let Scalar::Bytes(b) = eval_val(i, ctx, node_op)? else {
                return Err(EvalReject::Undefined);
            };
            let len = match std::str::from_utf8(b.as_ref()) {
                Ok(s) => s.chars().count(),
                Err(_) => b.len(),
            };
            Ok(Scalar::Number(
                i64::try_from(len).map_err(|_e| EvalReject::Undefined)?,
            ))
        }
        MatchValue::StripPrefix(i, fix) | MatchValue::StripSuffix(i, fix) => {
            let Scalar::Bytes(b) = eval_val(i, ctx, node_op)? else {
                return Err(EvalReject::Undefined);
            };
            let (n, pfx) = (
                fix.as_ref().as_bytes(),
                matches!(e, MatchValue::StripPrefix(..)),
            );
            Ok(Scalar::Bytes(match b {
                Cow::Borrowed(s) => Cow::Borrowed(
                    (if pfx {
                        s.strip_prefix(n)
                    } else {
                        s.strip_suffix(n)
                    })
                    .ok_or(EvalReject::Mismatch)?,
                ),
                Cow::Owned(v) => Cow::Owned(
                    (if pfx {
                        v.strip_prefix(n)
                    } else {
                        v.strip_suffix(n)
                    })
                    .ok_or(EvalReject::Mismatch)?
                    .to_vec(),
                ),
            }))
        }
        MatchValue::Add(l, r) | MatchValue::Subtract(l, r) => {
            let (Scalar::Number(a), Scalar::Number(b)) =
                (eval_val(l, ctx, node_op)?, eval_val(r, ctx, node_op)?)
            else {
                return Err(EvalReject::Undefined);
            };
            Ok(Scalar::Number(
                (if matches!(e, MatchValue::Add(..)) {
                    a.checked_add(b)
                } else {
                    a.checked_sub(b)
                })
                .ok_or(EvalReject::Undefined)?,
            ))
        }
    }
}

fn eval_prop<'a, N: Copy>(
    s: BoundSlot<N>,
    p: MatchProperty,
    ctx: &EvalCtx<'a, N>,
    node_op: &impl Fn(N) -> NodeOperator,
) -> Result<Scalar<'a>, EvalReject> {
    match p {
        MatchProperty::File => Ok(Scalar::Bytes(Cow::Borrowed(ctx.file.0.as_bytes()))),
        MatchProperty::Text => Ok(Scalar::Bytes(Cow::Borrowed(slice_bytes(
            ctx.source, s.start, s.end,
        )?))),
        MatchProperty::Op => {
            let DirectBoundNode::Node(n) = s.node else {
                return Err(EvalReject::Undefined);
            };
            let NodeOperator::Present { span, .. } = node_op(n) else {
                return Err(EvalReject::Undefined);
            };
            Ok(Scalar::Bytes(Cow::Borrowed(slice_bytes(
                ctx.source, span.start, span.end,
            )?)))
        }
        MatchProperty::FieldIndex => Ok(Scalar::Number(
            i64::try_from(s.field_index.0).map_err(|_e| EvalReject::Undefined)?,
        )),
        MatchProperty::Start => Ok(Scalar::Number(i64::from(s.start.0))),
        MatchProperty::End => Ok(Scalar::Number(i64::from(s.end.0))),
        MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
            let pos = if p == MatchProperty::EndLine {
                s.end.0.saturating_sub(1).max(s.start.0)
            } else {
                s.start.0
            };
            let off = usize::try_from(pos).map_err(|_e| EvalReject::Undefined)?;
            if off > ctx.source.len() {
                return Err(EvalReject::Undefined);
            }
            let line = ctx.line_starts.partition_point(|st| st.0 <= off);
            let v = if p == MatchProperty::Column {
                off - ctx
                    .line_starts
                    .get(line.checked_sub(1).ok_or(EvalReject::Undefined)?)
                    .ok_or(EvalReject::Undefined)?
                    .0
                    + 1
            } else {
                line
            };
            Ok(Scalar::Number(
                i64::try_from(v).map_err(|_e| EvalReject::Undefined)?,
            ))
        }
        MatchProperty::Fact(fp) => match &ctx
            .facts
            .iter()
            .find(|f| f.slot == s.slot && f.prop == fp)
            .ok_or(EvalReject::Undefined)?
            .val
        {
            SyntaxValue::BindingState(v) => Ok(Scalar::Bytes(Cow::Borrowed(
                NameText::from(*v).0.as_bytes(),
            ))),
            SyntaxValue::BindingAccess(v) => Ok(Scalar::Bytes(Cow::Borrowed(
                NameText::from(*v).0.as_bytes(),
            ))),
            SyntaxValue::PatternStatus(v) => Ok(Scalar::Bytes(Cow::Borrowed(
                NameText::from(*v).0.as_bytes(),
            ))),
            SyntaxValue::Number(n) => Ok(Scalar::Number(i64::from(*n))),
            SyntaxValue::Text(t) => Ok(Scalar::Bytes(Cow::Borrowed(t.as_bytes()))),
            SyntaxValue::FloatOrder { key, precision } => {
                Ok(Scalar::Float(key.as_str(), precision))
            }
            SyntaxValue::Expression(ek) => Ok(Scalar::Expression(ek)),
            SyntaxValue::Absent | SyntaxValue::Items(_) => Err(EvalReject::Undefined),
        },
    }
}

pub(super) fn eval_win<N: Copy>(
    e: &MatchValue,
    rows: &[FactRow<N>],
    src: &[u8],
) -> Result<i64, EvalReject> {
    fn ser<N: Copy>(s: &Series, rows: &[FactRow<N>]) -> Result<Vec<i64>, EvalReject> {
        match s {
            Series::Start(sl) => rows
                .iter()
                .map(|r| {
                    r.bindings
                        .iter()
                        .find(|b| b.slot == *sl)
                        .map(|x| i64::from(x.start.0))
                        .ok_or(EvalReject::Undefined)
                })
                .collect(),
            Series::Column(sl, pr) => rows
                .iter()
                .map(
                    |r| match r.facts.iter().find(|f| f.slot == *sl && f.prop == *pr) {
                        Some(FactEntry {
                            val: SyntaxValue::Number(n),
                            ..
                        }) => Ok(i64::from(*n)),
                        _ => Err(EvalReject::Undefined),
                    },
                )
                .collect(),
            Series::Difference(l, r) => ser(l, rows)?
                .into_iter()
                .zip(ser(r, rows)?)
                .map(|(a, b)| a.checked_sub(b).ok_or(EvalReject::Undefined))
                .collect(),
            Series::PriorMax(vs, ks) => {
                let mut out = ser(vs, rows)?;
                let mut ord: Vec<_> = ser(ks, rows)?.into_iter().zip(out.iter_mut()).collect();
                ord.sort_by_key(|(k, _)| *k);
                let mut best: Option<i64> = None;
                for (_, v) in ord {
                    let cur = *v;
                    *v = best.unwrap_or(cur);
                    best = Some(cur.max(*v));
                }
                Ok(out)
            }
        }
    }
    match e {
        MatchValue::Maximum(s) => ser(s, rows)?.into_iter().max().ok_or(EvalReject::Undefined),
        MatchValue::DistinctCount(s) => {
            i64::try_from(ser(s, rows)?.into_iter().collect::<BTreeSet<_>>().len())
                .map_err(|_e| EvalReject::Undefined)
        }
        MatchValue::SameSet(l, r) => {
            let (mut ls, mut rs) = (BTreeSet::new(), BTreeSet::new());
            for row in rows {
                let lb = row
                    .bindings
                    .iter()
                    .find(|s| s.slot == *l)
                    .ok_or(EvalReject::Undefined)?;
                let rb = row
                    .bindings
                    .iter()
                    .find(|s| s.slot == *r)
                    .ok_or(EvalReject::Undefined)?;
                let _ = ls.insert(slice_bytes(src, lb.start, lb.end)?);
                let _ = rs.insert(slice_bytes(src, rb.start, rb.end)?);
            }
            Ok(i64::from(ls == rs))
        }
        MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            eval_win(if has_win(a) == Flag::Raised { a } else { b }, rows, src)
        }
        _ => Err(EvalReject::Undefined),
    }
}

pub(super) fn render_item(prop: SyntaxProperty, item: &SyntaxItem) -> Result<String, WalkError> {
    let n: NameText<'static> = match (prop, &item.key) {
        (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(v)) => (*v).into(),
        (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(v)) => (*v).into(),
        (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(v)) => (*v).into(),
        (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(v)) => (*v).into(),
        (
            SyntaxProperty::PatternCharacter,
            SyntaxItemKey::PatternCharacter { escape, code_point },
        ) => {
            let not = NameText::from(*escape);
            return Ok(match escape {
                CharacterEscape::Octal(d) => format!("{} {d} U+{code_point:04X}", not.0),
                _ => format!("{} U+{code_point:04X}", not.0),
            });
        }
        (
            SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration,
            SyntaxItemKey::Text(t),
        ) => return Ok(t.to_string()),
        _ => return Err(WalkError::Library),
    };
    Ok(n.0.to_owned())
}
