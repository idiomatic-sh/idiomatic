//! Sibling key hashing, owned key extraction, and bucket insertion helpers (zero wildcard keys).

use super::super::constants::{
    CANONICAL_ZERO_FLOAT_KEY, F64_EXP_MASK, F64_MANT_MASK, KEY_TAG_BYTES, KEY_TAG_EXPR,
    KEY_TAG_FLOAT, KEY_TAG_NUM, KEY_TAG_TEXT, NAN_ASCII_KEY, NEG_ZERO_ASCII_KEY,
    NEGATIVE_ZERO_FLOAT_KEY, NEGATIVE_ZERO_INV_KEY,
};
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    EdgeKeyOwned, FloatKeyBytes, FloatKeyText, HashedKey, KeyHash, KeyNum, MatchKeyProbe,
};
use super::super::types::SiblingKeyCache;
use super::{MatcherSessionService, local};
use crate::direct_match::concepts::program_ir::schema::{BorrowedTextFact, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::schema::BoundSlot;
use compact_str::CompactString;
use rustc_hash::FxBuildHasher;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKeyPair, FloatPrecision, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, SyntaxFactBytesView};
use ryo_language::{ByteSpan, Count, Flag};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::hash::{BuildHasher as _, Hash as _, Hasher as _};
use std::str;

/// Test whether a canonical float ordering key encodes IEEE-754 NaN (never matches equal).
fn is_nan_float_key(key: FloatKeyBytes<'_>) -> Flag {
    if key.0.eq_ignore_ascii_case(NAN_ASCII_KEY) {
        return Flag::Raised;
    }
    if key.0.len() == 34 && key.0.first() == Some(&b'f') {
        let Some(&tag) = key.0.get(1) else {
            return Flag::Lowered;
        };
        let Some(low_bytes) = key.0.get(18..34) else {
            return Flag::Lowered;
        };
        let Ok(low_hex) = str::from_utf8(low_bytes) else {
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
fn normalize_float_key(key: FloatKeyBytes<'_>) -> FloatKeyBytes<'_> {
    if key.0 == NEGATIVE_ZERO_FLOAT_KEY
        || key.0 == NEGATIVE_ZERO_INV_KEY
        || key.0 == NEG_ZERO_ASCII_KEY
    {
        FloatKeyBytes(CANONICAL_ZERO_FLOAT_KEY)
    } else {
        key
    }
}

/// Hash a single normalized canonical float ordering key byte slice.
fn hash_float_key(norm: FloatKeyBytes<'_>) -> KeyHash {
    let mut hasher = FxBuildHasher.build_hasher();
    KEY_TAG_FLOAT.hash(&mut hasher);
    if let Ok(text) = str::from_utf8(norm.0) {
        text.hash(&mut hasher);
    } else {
        norm.0.hash(&mut hasher);
    }
    KeyHash(hasher.finish())
}

/// Insert a hashed sibling key for item index `cand_idx` into `cache.slots[kslot]`.
pub(super) fn record_key_hash<Node>(
    cache: &mut SiblingKeyCache<Node>,
    kslot: Count,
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
            Compatibility::from(ExpressionKeyPair {
                left: lhs,
                right: rhs,
            }) == Compatibility::Compatible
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

/// Hash a materialized syntax fact value for sibling key bucketing.
fn hash_fact_value(val: &SyntaxValue) -> MatchKeyProbe<HashedKey> {
    let mut hasher = FxBuildHasher.build_hasher();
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
            let key_ref = FloatKeyBytes(key.as_bytes());
            if is_nan_float_key(key_ref) == Flag::Raised {
                return MatchKeyProbe::Absent;
            }
            let primary_hash = hash_float_key(normalize_float_key(key_ref));
            match precision {
                FloatPrecision::Single | FloatPrecision::Double => {
                    MatchKeyProbe::Present(HashedKey::One(primary_hash))
                }
                FloatPrecision::Inferred(alt) => {
                    let alt_ref = FloatKeyBytes(alt.as_bytes());
                    if is_nan_float_key(alt_ref) == Flag::Raised {
                        return MatchKeyProbe::Absent;
                    }
                    let alt_hash = hash_float_key(normalize_float_key(alt_ref));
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

/// Verify that `span` lies within `src` without allocating.
#[inline]
fn validate_span(src: SourceBytes<'_>, span: ByteSpan) -> Result<(), WalkError> {
    local::slice_of(src, span).map(|_| ())
}

/// Convert normalized canonical float bytes into an owned `FloatKeyText`.
fn normalized_float_text(key: FloatKeyBytes<'_>) -> Result<FloatKeyText, WalkError> {
    let norm = normalize_float_key(key);
    let Ok(text) = str::from_utf8(norm.0) else {
        return Err(WalkError::Library);
    };
    Ok(FloatKeyText(text.to_owned()))
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Zero-allocation exact key verification on a bound slot against `wanted` during `EndSub`.
    #[inline]
    pub(super) fn slot_matches_key(
        &self,
        src: SourceBytes<'_>,
        slot: BoundSlot<T::Node>,
        prop: MatchProperty,
        wanted: &EdgeKeyOwned,
    ) -> Result<Flag, WalkError> {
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
                if BorrowedTextFact::from(fact_prop).0 == Flag::Raised =>
            {
                if let DirectBoundNode::Node(node) = slot.node {
                    let fact = self.tree.fact_bytes(node, fact_prop)?;
                    return Ok(match SyntaxFactBytesView::from(&fact) {
                        SyntaxFactBytesView::Bytes(slice)
                            if <&[u8]>::from(slice) == wanted_text.as_bytes() =>
                        {
                            Flag::Raised
                        }
                        SyntaxFactBytesView::Bytes(_) | SyntaxFactBytesView::Absent => {
                            Flag::Lowered
                        }
                    });
                }
                match self.eval_key(src, slot, prop)? {
                    MatchKeyProbe::Present(actual_key) => {
                        exact_key_matches(src, &actual_key, wanted)
                    }
                    MatchKeyProbe::Absent => Ok(Flag::Lowered),
                }
            }
            _ => match self.eval_key(src, slot, prop)? {
                MatchKeyProbe::Present(actual_key) => exact_key_matches(src, &actual_key, wanted),
                MatchKeyProbe::Absent => Ok(Flag::Lowered),
            },
        }
    }

    /// Compute the 64-bit sibling join key hash for `prop` on bound capture `slot`.
    pub(super) fn eval_key_hash(
        &self,
        src: SourceBytes<'_>,
        slot: BoundSlot<T::Node>,
        prop: MatchProperty,
    ) -> Result<MatchKeyProbe<HashedKey>, WalkError> {
        let mut hasher = FxBuildHasher.build_hasher();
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
                DirectBoundNode::Node(node) => match self.tree.operator(node) {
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
                if BorrowedTextFact::from(fact_prop).0 == Flag::Raised
                    && let DirectBoundNode::Node(node) = slot.node
                {
                    let fact = self.tree.fact_bytes(node, fact_prop)?;
                    return match SyntaxFactBytesView::from(&fact) {
                        SyntaxFactBytesView::Bytes(slice) => {
                            KEY_TAG_TEXT.hash(&mut hasher);
                            <&[u8]>::from(slice).hash(&mut hasher);
                            Ok(MatchKeyProbe::Present(HashedKey::One(KeyHash(
                                hasher.finish(),
                            ))))
                        }
                        SyntaxFactBytesView::Absent => Ok(MatchKeyProbe::Absent),
                    };
                }
                let val = self.read_bound_fact(slot.node, fact_prop)?;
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

    /// Extract the owned exact sibling join key for `prop` on bound capture `slot`.
    pub(super) fn eval_key(
        &self,
        src: SourceBytes<'_>,
        slot: BoundSlot<T::Node>,
        prop: MatchProperty,
    ) -> Result<MatchKeyProbe<EdgeKeyOwned>, WalkError> {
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
                DirectBoundNode::Node(node) => match self.tree.operator(node) {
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
                if BorrowedTextFact::from(fact_prop).0 == Flag::Raised
                    && let DirectBoundNode::Node(node) = slot.node
                {
                    let fact = self.tree.fact_bytes(node, fact_prop)?;
                    return match SyntaxFactBytesView::from(&fact) {
                        SyntaxFactBytesView::Bytes(slice) => match str::from_utf8(slice.into()) {
                            Ok(text) => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Text(
                                CompactString::from(text),
                            ))),
                            Err(_) => Err(WalkError::Library),
                        },
                        SyntaxFactBytesView::Absent => Ok(MatchKeyProbe::Absent),
                    };
                }
                match self.read_bound_fact(slot.node, fact_prop)? {
                    SyntaxValue::Number(num) => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(
                        KeyNum(i64::from(num)),
                    ))),
                    SyntaxValue::Text(text) => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Text(text))),
                    SyntaxValue::Expression(expr_key) => {
                        Ok(MatchKeyProbe::Present(EdgeKeyOwned::Expr(expr_key)))
                    }
                    SyntaxValue::FloatOrder { key, precision } => {
                        let key_ref = FloatKeyBytes(key.as_bytes());
                        if is_nan_float_key(key_ref) == Flag::Raised {
                            return Ok(MatchKeyProbe::Absent);
                        }
                        let norm_key = normalized_float_text(key_ref)?;
                        let norm_precision = match precision {
                            FloatPrecision::Single => FloatPrecision::Single,
                            FloatPrecision::Double => FloatPrecision::Double,
                            FloatPrecision::Inferred(alt) => {
                                let alt_ref = FloatKeyBytes(alt.as_bytes());
                                if is_nan_float_key(alt_ref) == Flag::Raised {
                                    return Ok(MatchKeyProbe::Absent);
                                }
                                FloatPrecision::Inferred(normalized_float_text(alt_ref)?.0)
                            }
                        };
                        Ok(MatchKeyProbe::Present(EdgeKeyOwned::Float {
                            key: norm_key,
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
}
