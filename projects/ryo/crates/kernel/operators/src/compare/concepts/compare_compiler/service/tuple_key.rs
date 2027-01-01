//! Length-prefixed byte encoding for compiled tuple-set membership rows.

use super::super::super::ir::schema::EncodedTuple;
use super::super::constants::TUPLE_KEY_RETAIN_CAP;
use super::super::types::TupleEncodeBuf;
use ryo_relations::description::types::WordText;

/// Encode one fixed-arity `WordText` tuple row into a length-prefixed `EncodedTuple` using `buf`.
pub(super) fn encode_word_row(buf: &mut TupleEncodeBuf, row: &[WordText]) -> EncodedTuple {
    buf.0.clear();
    if buf.0.capacity() > TUPLE_KEY_RETAIN_CAP {
        buf.0.shrink_to(TUPLE_KEY_RETAIN_CAP);
    }
    for item in row {
        let bytes = item.as_ref().as_bytes();
        buf.0.push(0x01_u8);
        buf.0.extend_from_slice(&bytes.len().to_le_bytes());
        buf.0.extend_from_slice(bytes);
    }
    EncodedTuple(Box::<[u8]>::from(buf.0.as_slice()))
}
