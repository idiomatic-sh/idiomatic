//! Iterative stack-based shape and edge parser for `PatternService`.

use super::cursor::{ParseCursor, WhereAccumulator};
use super::shape_steps::{
    EdgeCounting, EdgeDestination, FieldContainsWrap, ParsedShape, PendingEdge, PendingSlot,
    ShapeFrame, ShapeStep, read_edge_prefix, read_shape_head,
};
use crate::pattern::constants as words;
use crate::pattern::schema::{AllowInlineFacts, InlineFactPolicy, Punctuation};
use crate::pattern::types::{PatternAxis, PatternPath, Quantifier, WrittenPattern};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault};

/// A nested shape, optionally prefixed by a capture and element class.
pub(super) fn read_tree<T>(input: &mut ParseCursor<'_, '_, T>) -> Result<WrittenPattern, ByteOffset>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    let shape = read_shape(input, AllowInlineFacts)?;
    if shape.conditions.is_empty() && shape.or_groups.is_empty() {
        Ok(shape.pattern)
    } else {
        Err(input.offset())
    }
}

/// Match-level scalar comparisons may refer to any positive binding.
pub(super) fn read_shape<T, P>(
    input: &mut ParseCursor<'_, '_, T>,
    policy: P,
) -> Result<ParsedShape, ByteOffset>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    P: InlineFactPolicy,
{
    let mut stack: Vec<ShapeFrame> = Vec::with_capacity(8);
    let mut step = ShapeStep::EnterShape;
    let mut root = loop {
        step = match step {
            ShapeStep::EnterShape => {
                let pattern = read_shape_head(input)?;
                stack.push(ShapeFrame {
                    pattern,
                    pending: PendingSlot::Idle,
                });
                ShapeStep::AfterHeader
            }
            ShapeStep::AfterHeader => {
                if input.mark(Punctuation('{')).is_ok() {
                    if input.mark(Punctuation('}')).is_ok() {
                        ShapeStep::AfterBlockClose
                    } else {
                        let pending = read_edge_prefix(input, EdgeDestination::Primary)?;
                        let Some(frame) = stack.last_mut() else {
                            return Err(input.offset());
                        };
                        frame.pending = PendingSlot::Edge(pending);
                        ShapeStep::EnterShape
                    }
                } else {
                    ShapeStep::CheckWithin
                }
            }
            ShapeStep::AfterBlockEdge(dest) => {
                if input.mark(Punctuation('}')).is_ok() {
                    ShapeStep::AfterBlockClose
                } else {
                    input.mark(Punctuation(','))?;
                    let pending = read_edge_prefix(input, dest)?;
                    let Some(frame) = stack.last_mut() else {
                        return Err(input.offset());
                    };
                    frame.pending = PendingSlot::Edge(pending);
                    ShapeStep::EnterShape
                }
            }
            ShapeStep::AfterBlockClose => {
                let Some(frame) = stack.last_mut() else {
                    return Err(input.offset());
                };
                frame.step_after_block_close(input)?
            }
            ShapeStep::CheckWithin => {
                if input.keyword(words::WITHIN).is_ok() {
                    input.keyword(words::NEAREST)?;
                    let Some(frame) = stack.last_mut() else {
                        return Err(input.offset());
                    };
                    frame.pending = PendingSlot::Edge(PendingEdge {
                        axis: PatternAxis::Nearest,
                        through: PatternPath::Direct,
                        seal: Quantifier::Exists,
                        counting: EdgeCounting::Plain,
                        field_contains: FieldContainsWrap::Direct,
                        destination: EdgeDestination::WithinNearest,
                    });
                    ShapeStep::EnterShape
                } else {
                    ShapeStep::FinishFrame
                }
            }
            ShapeStep::FinishFrame => {
                let Some(mut frame) = stack.pop() else {
                    return Err(input.offset());
                };
                if stack.is_empty() {
                    break frame.pattern;
                }
                frame.read_nested_where(input)?;
                let Some(parent) = stack.last_mut() else {
                    return Err(input.offset());
                };
                parent.deliver_nested_target(input, frame.pattern)?
            }
        };
    };
    let mut conditions = Vec::new();
    let mut or_groups = Vec::new();
    if input.keyword(words::WHERE).is_ok() {
        let mut acc = WhereAccumulator {
            tree: &mut root,
            conditions: &mut conditions,
            or_groups: &mut or_groups,
        };
        input.where_clause(&mut acc, policy)?;
    }
    Ok(ParsedShape {
        pattern: root,
        conditions,
        or_groups,
    })
}
