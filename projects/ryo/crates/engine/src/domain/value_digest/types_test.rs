//! Unit proofs exercising canonical discriminants and `MatchValue` / `Series` worklist stepping.

use super::types::{FlowOperatorTag, SyntaxPropertyTag};
use crate::domain::match_digest::types::{CanonicalAtom, CanonicalI64, MatchWork, MatchWorkBuf};
use ryo_plan::pattern_plan::types::MatchValue;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::schema::FlowOperator;
use ryo_relations::description::types::SyntaxProperty;
use ryo_ryoql::query_tokens::types::WordText;

#[test]
fn value_digest_steps_nested_values_and_tags_deterministically() {
    assert_eq!(
        SyntaxPropertyTag::from(SyntaxProperty::ConstantKey),
        SyntaxPropertyTag(40_u8)
    );
    assert_eq!(
        FlowOperatorTag::from(FlowOperator::Decrement),
        FlowOperatorTag(48_u8)
    );
    let expr = MatchValue::Concat(
        Box::new(MatchValue::Bytes(WordText::from("x"))),
        Box::new(MatchValue::Number(Integer::from(99_i64))),
    );
    let mut buf = MatchWorkBuf {
        out: Vec::with_capacity(8_usize),
        stack: vec![MatchWork::Value(&expr)],
    };
    while let Some(work) = buf.stack.pop() {
        buf += work;
    }
    assert!(buf.out.contains(&CanonicalAtom::I64(CanonicalI64(99_i64))));
}
