//! Evaluated Stage-2 runtime scalar value schema with non-recursive iterative `Drop`.

use super::super::ir::schema::{ScalarInt, TextCow};
use crate::direct_match::schema::NodeIdentity;
use ryo_language::Offset;
use std::mem;

/// Evaluated runtime scalar value inside Stage-2 expression evaluation.
#[derive(Debug)]
pub(super) enum EvalValue<'a> {
    /// Borrowed or owned UTF-8 text (`Text` or `File`).
    Str(TextCow<'a>),
    /// Signed 64-bit integer.
    Num(ScalarInt),
    /// File-qualified byte span.
    Span {
        /// File path.
        file: TextCow<'a>,
        /// Inclusive start byte offset.
        start: Offset,
        /// Exclusive end byte offset.
        end: Offset,
    },
    /// Stage-1 node/token witness identity.
    Witness(NodeIdentity),
    /// Fixed-arity tuple of scalar values.
    Tuple(Vec<Self>),
}

impl Drop for EvalValue<'_> {
    fn drop(&mut self) {
        let Self::Tuple(items) = self else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let mut stack = mem::take(items);
        while let Some(mut node) = stack.pop() {
            if let Self::Tuple(children) = &mut node
                && !children.is_empty()
            {
                stack.append(children);
            }
        }
    }
}
