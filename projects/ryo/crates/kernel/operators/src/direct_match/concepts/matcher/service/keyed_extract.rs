//! Sibling key hashing, owned key extraction, and bucket insertion helpers (zero wildcard keys).

use super::super::constants::{
    KEY_TAG_BYTES, KEY_TAG_EXPR, KEY_TAG_FLOAT, KEY_TAG_NUM, KEY_TAG_TEXT,
};
use super::super::interface::MatcherServicePort;
use super::super::types::{
    EdgeKeyOwned, FloatKeyText, HashedKey, KeyHash, KeyNum, MatchKeyProbe, SiblingKeyCache,
};
use super::{MatcherSessionService, checks, local};
use crate::direct_match::schema::internal::DirectBoundNode;
use crate::direct_match::schema::{BoundSlot, MatcherObserver, SourceBytes};
use rustc_hash::FxHasher;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, FloatPrecision, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FactBytesMatch, NodeOperator};
use ryo_language::{ByteSpan, Count, Flag};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::hash::{Hash as _, Hasher as _};

/// Canonical positive-zero float ordering key (`f1` + 32 zero hex digits).
const CANONICAL_ZERO_FLOAT_KEY: &str = "f100000000000000000000000000000000";
/// Negative-zero IEEE-754 bit encoding if emitted directly with sign tag `'1'`.
const NEGATIVE_ZERO_FLOAT_KEY: &str = "f100000000000000008000000000000000";
/// Negative-zero inverted encoding if emitted with sign tag `'0'`.
const NEGATIVE_ZERO_INV_KEY: &str = "f0ffffffffffffffff7fffffffffffffff";
/// IEEE-754 binary64 exponent mask.
const F64_EXP_MASK: u64 = 0x7ff0_0000_0000_0000;
/// IEEE-754 binary64 significand mask.
const F64_MANT_MASK: u64 = 0x000f_ffff_ffff_ffff;

/// Test whether a canonical float ordering key encodes IEEE-754 NaN (never matches equal).
fn is_nan_float_key(key: &str) -> Flag {
    if key.eq_ignore_ascii_case("nan") {
        return Flag::Raised;
    }
    let bytes = key.as_bytes();
    if bytes.len() == 34 && bytes.first() == Some(&b'f') {
        let Some(&tag) = bytes.get(1) else {
            return Flag::Lowered;
        };
        let Some(low_hex) = key.get(18..34) else {
            return Flag::Lowered;
        };
        if let Ok(raw_bits) = u64::from_str_radix(low_hex, 16) {
            let bits = if tag == b'0' { !raw_bits } else { raw_bits };
            if (bits & F64_EXP_MASK) == F64_EXP_MASK && (bits & F64_MANT_MASK) != 0 {
                return Flag::Raised;
            }
        }
    }
    Flag::Lowered
}

/// Normalize `-0.0` float ordering keys to `+0.0` so signed zeroes hash and compare identically.
fn normalize_float_key(key: &str) -> &str {
    if key == NEGATIVE_ZERO_FLOAT_KEY || key == NEGATIVE_ZERO_INV_KEY || key == "-0.0" {
        CANONICAL_ZERO_FLOAT_KEY
    } else {
        key
    }
}

/// Hash a single normalized canonical float ordering key string.
fn hash_float_key(norm: &str) -> KeyHash {
    let mut hasher = FxHasher::default();
    KEY_TAG_FLOAT.hash(&mut hasher);
    norm.hash(&mut hasher);
    KeyHash(hasher.finish())
}

/// Insert a hashed sibling key for item index `cand_idx` into `cache.slots[kslot]`.
pub(super) fn record_key_hash<Node>(
    cache: &mut SiblingKeyCache<Node>,
    kslot: usize,
    key_hash: HashedKey,
    cand_idx: Count,
) -> Result<(), WalkError> {
    match key_hash {
        HashedKey::One(hash_val) => cache.insert_one_hash(kslot, hash_val, cand_idx),
        HashedKey::Two(first_hash, second_hash) => {
            cache.insert_one_hash(kslot, first_hash, cand_idx)?;
            if second_hash != first_hash {
                cache.insert_one_hash(kslot, second_hash, cand_idx)?;
            }
            Ok(())
        }
    }
}

/// Test exact equality between two owned sibling keys (matching canonical `local_join` semantics).
pub(super) fn exact_key_matches(
    src: SourceBytes<'_>,
    actual: &EdgeKeyOwned,
    wanted: &EdgeKeyOwned,
) -> Result<Flag, WalkError> {
    let matched = match (actual, wanted) {
        (EdgeKeyOwned::SourceSpan(lhs), EdgeKeyOwned::SourceSpan(rhs)) => {
            local::slice_of(src, *lhs)?.0 == local::slice_of(src, *rhs)?.0
        }
        (EdgeKeyOwned::Number(lhs), EdgeKeyOwned::Number(rhs)) => lhs == rhs,
        (EdgeKeyOwned::Text(lhs), EdgeKeyOwned::Text(rhs)) => lhs == rhs,
        (
            EdgeKeyOwned::Float {
                precision: FloatPrecision::Inferred(inferred),
                ..
            },
            EdgeKeyOwned::Float {
                key: rhs_key,
                precision: FloatPrecision::Single,
            },
        ) => inferred.as_str() == rhs_key.0.as_str(),
        (
            EdgeKeyOwned::Float {
                key: lhs_key,
                precision: FloatPrecision::Single,
            },
            EdgeKeyOwned::Float {
                precision: FloatPrecision::Inferred(inferred),
                ..
            },
        ) => lhs_key.0.as_str() == inferred.as_str(),
        (EdgeKeyOwned::Float { key: lhs_key, .. }, EdgeKeyOwned::Float { key: rhs_key, .. }) => {
            lhs_key == rhs_key
        }
        (EdgeKeyOwned::Expr(lhs), EdgeKeyOwned::Expr(rhs)) => {
            Compatibility::from((lhs, rhs)) == Compatibility::Compatible
        }
        (
            EdgeKeyOwned::SourceSpan(_)
            | EdgeKeyOwned::Number(_)
            | EdgeKeyOwned::Text(_)
            | EdgeKeyOwned::Float { .. }
            | EdgeKeyOwned::Expr(_),
            EdgeKeyOwned::SourceSpan(_)
            | EdgeKeyOwned::Number(_)
            | EdgeKeyOwned::Text(_)
            | EdgeKeyOwned::Float { .. }
            | EdgeKeyOwned::Expr(_),
        ) => false,
    };
    Ok(if matched { Flag::Raised } else { Flag::Lowered })
}

/// Zero-allocation exact key verification on a bound slot against `wanted` during `EndSub`.
#[inline]
pub(super) fn slot_matches_key<Owner, T, O>(
    session: &MatcherSessionService<'_, Owner, T, O>,
    src: SourceBytes<'_>,
    slot: BoundSlot<T::Node>,
    prop: MatchProperty,
    wanted: &EdgeKeyOwned,
) -> Result<Flag, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    match (prop, wanted) {
        (MatchProperty::Text, EdgeKeyOwned::SourceSpan(wanted_span)) => {
            let lhs = local::slice_of(
                src,
                ByteSpan {
                    start: slot.start,
                    end: slot.end,
                },
            )?;
            let rhs = local::slice_of(src, *wanted_span)?;
            Ok(if lhs.0 == rhs.0 {
                Flag::Raised
            } else {
                Flag::Lowered
            })
        }
        (MatchProperty::Fact(fact_prop), EdgeKeyOwned::Text(wanted_text))
            if local::is_borrowed_text_fact(fact_prop) == Flag::Raised =>
        {
            if let DirectBoundNode::Node(node) = slot.node {
                return Ok(
                    match session.tree.with_fact_bytes(node, fact_prop, |bytes| {
                        if bytes == wanted_text.as_bytes() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        }
                    })? {
                        FactBytesMatch::Found(flag) => flag,
                        FactBytesMatch::Absent => Flag::Lowered,
                    },
                );
            }
            match eval_key(session, src, slot, prop)? {
                MatchKeyProbe::Present(actual_key) => exact_key_matches(src, &actual_key, wanted),
                MatchKeyProbe::Absent => Ok(Flag::Lowered),
            }
        }
        _ => match eval_key(session, src, slot, prop)? {
            MatchKeyProbe::Present(actual_key) => exact_key_matches(src, &actual_key, wanted),
            MatchKeyProbe::Absent => Ok(Flag::Lowered),
        },
    }
}

/// Hash a materialized syntax fact value for sibling key bucketing.
fn hash_fact_value(val: &SyntaxValue) -> MatchKeyProbe<HashedKey> {
    let mut hasher = FxHasher::default();
    match val {
        SyntaxValue::Number(num) => {
            KEY_TAG_NUM.hash(&mut hasher);
            i64::from(*num).hash(&mut hasher);
            MatchKeyProbe::Present(HashedKey::One(KeyHash(hasher.finish())))
        }
        SyntaxValue::Text(text) => {
            KEY_TAG_TEXT.hash(&mut hasher);
            text.as_bytes().hash(&mut hasher);
            MatchKeyProbe::Present(HashedKey::One(KeyHash(hasher.finish())))
        }
        SyntaxValue::Expression(expr_key) => {
            KEY_TAG_EXPR.hash(&mut hasher);
            expr_key.shape.as_ref().hash(&mut hasher);
            expr_key.literals.len().hash(&mut hasher);
            MatchKeyProbe::Present(HashedKey::One(KeyHash(hasher.finish())))
        }
        SyntaxValue::FloatOrder { key, precision } => {
            if is_nan_float_key(key.as_str()) == Flag::Raised {
                return MatchKeyProbe::Absent;
            }
            let primary_hash = hash_float_key(normalize_float_key(key.as_str()));
            match precision {
                FloatPrecision::Single | FloatPrecision::Double => {
                    MatchKeyProbe::Present(HashedKey::One(primary_hash))
                }
                FloatPrecision::Inferred(alt) => {
                    if is_nan_float_key(alt.as_str()) == Flag::Raised {
                        return MatchKeyProbe::Absent;
                    }
                    let alt_hash = hash_float_key(normalize_float_key(alt.as_str()));
                    if alt_hash == primary_hash {
                        MatchKeyProbe::Present(HashedKey::One(primary_hash))
                    } else {
                        MatchKeyProbe::Present(HashedKey::Two(primary_hash, alt_hash))
                    }
                }
            }
        }
        SyntaxValue::Absent
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Items(_) => MatchKeyProbe::Absent,
    }
}

/// Compute the 64-bit sibling join key hash for `prop` on bound capture `slot`.
pub(super) fn eval_key_hash<Owner, T, O>(
    session: &MatcherSessionService<'_, Owner, T, O>,
    src: SourceBytes<'_>,
    slot: BoundSlot<T::Node>,
    prop: MatchProperty,
) -> Result<MatchKeyProbe<HashedKey>, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    let mut hasher = FxHasher::default();
    match prop {
        MatchProperty::Text => {
            let bytes = local::slice_of(
                src,
                ByteSpan {
                    start: slot.start,
                    end: slot.end,
                },
            )?;
            KEY_TAG_BYTES.hash(&mut hasher);
            bytes.0.hash(&mut hasher);
            Ok(MatchKeyProbe::Present(HashedKey::One(KeyHash(
                hasher.finish(),
            ))))
        }
        MatchProperty::Op => match slot.node {
            DirectBoundNode::Node(node) => match session.tree.operator(node) {
                NodeOperator::Present { span, .. } => {
                    let bytes = local::slice_of(src, span)?;
                    KEY_TAG_BYTES.hash(&mut hasher);
                    bytes.0.hash(&mut hasher);
                    Ok(MatchKeyProbe::Present(HashedKey::One(KeyHash(
                        hasher.finish(),
                    ))))
                }
                NodeOperator::Absent => Ok(MatchKeyProbe::Absent),
            },
            DirectBoundNode::Token { .. } | DirectBoundNode::Leaf => Ok(MatchKeyProbe::Absent),
        },
        MatchProperty::Start => {
            KEY_TAG_NUM.hash(&mut hasher);
            i64::from(slot.start.0).hash(&mut hasher);
            Ok(MatchKeyProbe::Present(HashedKey::One(KeyHash(
                hasher.finish(),
            ))))
        }
        MatchProperty::End => {
            KEY_TAG_NUM.hash(&mut hasher);
            i64::from(slot.end.0).hash(&mut hasher);
            Ok(MatchKeyProbe::Present(HashedKey::One(KeyHash(
                hasher.finish(),
            ))))
        }
        MatchProperty::FieldIndex => {
            let Ok(index_num) = i64::try_from(slot.field_index.0) else {
                return Err(WalkError::Library);
            };
            KEY_TAG_NUM.hash(&mut hasher);
            index_num.hash(&mut hasher);
            Ok(MatchKeyProbe::Present(HashedKey::One(KeyHash(
                hasher.finish(),
            ))))
        }
        MatchProperty::Fact(fact_prop) => {
            if local::is_borrowed_text_fact(fact_prop) == Flag::Raised
                && let DirectBoundNode::Node(node) = slot.node
            {
                return match session.tree.with_fact_bytes(node, fact_prop, |bytes| {
                    KEY_TAG_TEXT.hash(&mut hasher);
                    bytes.hash(&mut hasher);
                    HashedKey::One(KeyHash(hasher.finish()))
                })? {
                    FactBytesMatch::Found(key_hash) => Ok(MatchKeyProbe::Present(key_hash)),
                    FactBytesMatch::Absent => Ok(MatchKeyProbe::Absent),
                };
            }
            let val = checks::read_bound_fact(session, slot.node, fact_prop)?;
            Ok(hash_fact_value(&val))
        }
        MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column => Err(WalkError::Library),
    }
}

/// Verify that `span` lies within `src` without allocating.
#[inline]
fn validate_span(src: SourceBytes<'_>, span: ByteSpan) -> Result<(), WalkError> {
    local::slice_of(src, span).map(|_| ())
}

/// Extract the owned exact sibling join key for `prop` on bound capture `slot`.
pub(super) fn eval_key<Owner, T, O>(
    session: &MatcherSessionService<'_, Owner, T, O>,
    src: SourceBytes<'_>,
    slot: BoundSlot<T::Node>,
    prop: MatchProperty,
) -> Result<MatchKeyProbe<EdgeKeyOwned>, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    match prop {
        MatchProperty::Text => {
            let span = ByteSpan {
                start: slot.start,
                end: slot.end,
            };
            validate_span(src, span)?;
            Ok(MatchKeyProbe::Present(EdgeKeyOwned::SourceSpan(span)))
        }
        MatchProperty::Op => match slot.node {
            DirectBoundNode::Node(node) => match session.tree.operator(node) {
                NodeOperator::Present { span, .. } => {
                    validate_span(src, span)?;
                    Ok(MatchKeyProbe::Present(EdgeKeyOwned::SourceSpan(span)))
                }
                NodeOperator::Absent => Ok(MatchKeyProbe::Absent),
            },
            DirectBoundNode::Token { .. } | DirectBoundNode::Leaf => Ok(MatchKeyProbe::Absent),
        },
        MatchProperty::Start => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(KeyNum(
            i64::from(slot.start.0),
        )))),
        MatchProperty::End => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(KeyNum(
            i64::from(slot.end.0),
        )))),
        MatchProperty::FieldIndex => {
            let Ok(index_num) = i64::try_from(slot.field_index.0) else {
                return Err(WalkError::Library);
            };
            Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(KeyNum(
                index_num,
            ))))
        }
        MatchProperty::Fact(fact_prop) => {
            if local::is_borrowed_text_fact(fact_prop) == Flag::Raised
                && let DirectBoundNode::Node(node) = slot.node
            {
                return match session.tree.with_fact_bytes(node, fact_prop, |bytes| {
                    std::str::from_utf8(bytes)
                        .ok()
                        .map(compact_str::CompactString::from)
                })? {
                    FactBytesMatch::Found(Some(text)) => {
                        Ok(MatchKeyProbe::Present(EdgeKeyOwned::Text(text)))
                    }
                    FactBytesMatch::Found(None) => Err(WalkError::Library),
                    FactBytesMatch::Absent => Ok(MatchKeyProbe::Absent),
                };
            }
            match checks::read_bound_fact(session, slot.node, fact_prop)? {
                SyntaxValue::Number(num) => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(
                    KeyNum(i64::from(num)),
                ))),
                SyntaxValue::Text(text) => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Text(text))),
                SyntaxValue::Expression(expr_key) => {
                    Ok(MatchKeyProbe::Present(EdgeKeyOwned::Expr(expr_key)))
                }
                SyntaxValue::FloatOrder { key, precision } => {
                    if is_nan_float_key(key.as_str()) == Flag::Raised {
                        return Ok(MatchKeyProbe::Absent);
                    }
                    let norm_key = normalize_float_key(key.as_str()).to_owned();
                    let norm_precision = match precision {
                        FloatPrecision::Single => FloatPrecision::Single,
                        FloatPrecision::Double => FloatPrecision::Double,
                        FloatPrecision::Inferred(alt) => {
                            if is_nan_float_key(alt.as_str()) == Flag::Raised {
                                return Ok(MatchKeyProbe::Absent);
                            }
                            FloatPrecision::Inferred(normalize_float_key(alt.as_str()).to_owned())
                        }
                    };
                    Ok(MatchKeyProbe::Present(EdgeKeyOwned::Float {
                        key: FloatKeyText(norm_key),
                        precision: norm_precision,
                    }))
                }
                SyntaxValue::Absent
                | SyntaxValue::PatternStatus(_)
                | SyntaxValue::BindingState(_)
                | SyntaxValue::BindingAccess(_)
                | SyntaxValue::Items(_) => Ok(MatchKeyProbe::Absent),
            }
        }
        MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column => Err(WalkError::Library),
    }
}
