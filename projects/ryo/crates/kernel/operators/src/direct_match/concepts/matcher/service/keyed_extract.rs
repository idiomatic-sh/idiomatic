//! Sibling key hashing, owned key extraction, and bucket insertion helpers.

use super::MatcherSessionService;
use super::local;
use super::super::constants::{
    KEY_LIT_DOUBLE, KEY_LIT_INT, KEY_TAG_BYTES, KEY_TAG_EXPR, KEY_TAG_NUM, KEY_TAG_TEXT,
};
use super::super::interface::MatcherServicePort;
use super::super::types::{
    DoubleBits, EdgeKeyOwned, ExactKeyLiteral, HashedKey, KeyBytes, KeyHash, KeyNum, MatchKeyProbe,
    MatchKeyText, SiblingBucket, SiblingKeyIndex,
};
use crate::direct_match::schema::{BoundSlot, DirectBoundNode, SourceBytes};
use rustc_hash::FxHasher;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{LiteralKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Count};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::hash::{Hash, Hasher};

pub(super) fn record_key_hash<Node>(
    index: &mut SiblingKeyIndex<Node>,
    kh: HashedKey,
    ci: Count,
) {
    match kh {
        HashedKey::Wild => {
            if index.wildcards.last() != Some(&ci) {
                index.wildcards.push(ci);
            }
        }
        HashedKey::Hash(hv) => {
            if let Some(entry) = index.buckets.get_mut(&hv) {
                entry.push_dedup(ci);
            } else {
                index.buckets.extend([(hv, SiblingBucket::One(ci))]);
            }
        }
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    pub(super) fn eval_key_hash(
        &self,
        src: SourceBytes<'_>,
        slot: BoundSlot<T::Node>,
        prop: MatchProperty,
    ) -> Result<MatchKeyProbe<HashedKey>, WalkError> {
        let mut h = FxHasher::default();
        match prop {
            MatchProperty::Text => {
                let b = local::slice_of(
                    src,
                    ByteSpan {
                        start: slot.start,
                        end: slot.end,
                    },
                )?;
                KEY_TAG_BYTES.hash(&mut h);
                b.0.hash(&mut h);
                Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
            }
            MatchProperty::Op => match slot.node {
                DirectBoundNode::Node(n) => match self.tree.operator(n) {
                    NodeOperator::Present { span, .. } => {
                        let b = local::slice_of(src, span)?;
                        KEY_TAG_BYTES.hash(&mut h);
                        b.0.hash(&mut h);
                        Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
                    }
                    _ => Ok(MatchKeyProbe::Absent),
                },
                _ => Ok(MatchKeyProbe::Absent),
            },
            MatchProperty::Start => {
                KEY_TAG_NUM.hash(&mut h);
                i64::from(slot.start.0).hash(&mut h);
                Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
            }
            MatchProperty::End => {
                KEY_TAG_NUM.hash(&mut h);
                i64::from(slot.end.0).hash(&mut h);
                Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
            }
            MatchProperty::FieldIndex => {
                KEY_TAG_NUM.hash(&mut h);
                i64::try_from(slot.field_index.0)
                    .map_err(|_| WalkError::Library)?
                    .hash(&mut h);
                Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
            }
            MatchProperty::Fact(p) => match self.read_bound_fact(slot.node, p)? {
                SyntaxValue::Number(n) => {
                    KEY_TAG_NUM.hash(&mut h);
                    i64::from(n).hash(&mut h);
                    Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
                }
                SyntaxValue::Text(s) => {
                    KEY_TAG_TEXT.hash(&mut h);
                    s.as_str().hash(&mut h);
                    Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
                }
                SyntaxValue::Expression(ek) => {
                    KEY_TAG_EXPR.hash(&mut h);
                    ek.shape.as_ref().hash(&mut h);
                    ek.literals.len().hash(&mut h);
                    for l in &ek.literals {
                        match l {
                            LiteralKey::Integer(d) if !d.is_empty() => {
                                KEY_LIT_INT.hash(&mut h);
                                d.as_ref().hash(&mut h);
                            }
                            LiteralKey::Double(bits) => {
                                KEY_LIT_DOUBLE.hash(&mut h);
                                bits.hash(&mut h);
                            }
                            _ => return Ok(MatchKeyProbe::Present(HashedKey::Wild)),
                        }
                    }
                    Ok(MatchKeyProbe::Present(HashedKey::Hash(KeyHash(h.finish()))))
                }
                SyntaxValue::FloatOrder { .. } => Ok(MatchKeyProbe::Present(HashedKey::Wild)),
                _ => Ok(MatchKeyProbe::Absent),
            },
            _ => Err(WalkError::Library),
        }
    }

    pub(super) fn eval_key(
        &self,
        src: SourceBytes<'_>,
        slot: BoundSlot<T::Node>,
        prop: MatchProperty,
    ) -> Result<MatchKeyProbe<EdgeKeyOwned>, WalkError> {
        match prop {
            MatchProperty::Text => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Bytes(KeyBytes(
                local::slice_of(
                    src,
                    ByteSpan {
                        start: slot.start,
                        end: slot.end,
                    },
                )?
                .0
                .into(),
            )))),
            MatchProperty::Op => match slot.node {
                DirectBoundNode::Node(n) => match self.tree.operator(n) {
                    NodeOperator::Present { span, .. } => Ok(MatchKeyProbe::Present(
                        EdgeKeyOwned::Bytes(KeyBytes(local::slice_of(src, span)?.0.into())),
                    )),
                    _ => Ok(MatchKeyProbe::Absent),
                },
                _ => Ok(MatchKeyProbe::Absent),
            },
            MatchProperty::Start => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(KeyNum(
                i64::from(slot.start.0),
            )))),
            MatchProperty::End => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(KeyNum(
                i64::from(slot.end.0),
            )))),
            MatchProperty::FieldIndex => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(KeyNum(
                i64::try_from(slot.field_index.0).map_err(|_| WalkError::Library)?,
            )))),
            MatchProperty::Fact(p) => match self.read_bound_fact(slot.node, p)? {
                SyntaxValue::Number(n) => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Number(KeyNum(
                    i64::from(n),
                )))),
                SyntaxValue::Text(s) => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Text(s))),
                SyntaxValue::Expression(ek) => {
                    let mut lits = Vec::with_capacity(ek.literals.len());
                    for l in &ek.literals {
                        match l {
                            LiteralKey::Integer(d) if !d.is_empty() => {
                                lits.push(ExactKeyLiteral::Integer(MatchKeyText(d.clone())))
                            }
                            LiteralKey::Double(bits) => {
                                lits.push(ExactKeyLiteral::Double(DoubleBits(*bits)))
                            }
                            _ => return Ok(MatchKeyProbe::Present(EdgeKeyOwned::Wild)),
                        }
                    }
                    Ok(MatchKeyProbe::Present(EdgeKeyOwned::Expr {
                        shape: MatchKeyText(ek.shape),
                        literals: lits.into_boxed_slice(),
                    }))
                }
                SyntaxValue::FloatOrder { .. } => Ok(MatchKeyProbe::Present(EdgeKeyOwned::Wild)),
                _ => Ok(MatchKeyProbe::Absent),
            },
            _ => Err(WalkError::Library),
        }
    }
}
