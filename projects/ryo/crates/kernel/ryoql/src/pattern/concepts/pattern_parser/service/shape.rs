//! Iterative structural shape parser (zero call-stack recursion).

use super::super::types::{
    EdgeCounting, EdgeDestination, FieldContainsWrap, ParseStream, ParsedShape, PendingEdge,
    PendingSlot, ShapeFrame, ShapeStep, WhereTail,
};
use crate::pattern::constants as words;
use crate::pattern::schema::{ALLOW_INLINE_FACTS, FactPolicy, Punctuation};
use crate::pattern::types::{PatternAxis, PatternPath, Quantifier, WrittenPattern};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault};

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Handle `{ ... }` immediately after a shape header.
    fn step_after_header(&mut self, frame: &mut ShapeFrame) -> Result<ShapeStep, ByteOffset> {
        if self.consume_mark(Punctuation('{')).is_ok() {
            if self.consume_mark(Punctuation('}')).is_ok() {
                Ok(ShapeStep::AfterBlockClose)
            } else {
                let pending = self.parse_edge_prefix(EdgeDestination::Primary)?;
                frame.pending = PendingSlot::Edge(pending);
                Ok(ShapeStep::EnterShape)
            }
        } else {
            Ok(ShapeStep::CheckWithin)
        }
    }

    /// Continue parsing inside an open `{ ... }` block after finishing one edge (`}` or `,`).
    fn step_after_block_edge(
        &mut self,
        frame: &mut ShapeFrame,
        dest: EdgeDestination,
    ) -> Result<ShapeStep, ByteOffset> {
        if self.consume_mark(Punctuation('}')).is_ok() {
            Ok(ShapeStep::AfterBlockClose)
        } else {
            self.consume_mark(Punctuation(','))?;
            let pending = self.parse_edge_prefix(dest)?;
            frame.pending = PendingSlot::Edge(pending);
            Ok(ShapeStep::EnterShape)
        }
    }

    /// Check for an optional trailing `within nearest <target>` edge on `frame`.
    fn step_check_within(&mut self, frame: &mut ShapeFrame) -> Result<ShapeStep, ByteOffset> {
        if self.consume_keyword(words::WITHIN).is_ok() {
            self.consume_keyword(words::NEAREST)?;
            frame.pending = PendingSlot::Edge(PendingEdge {
                axis: PatternAxis::Nearest,
                through: PatternPath::Direct,
                seal: Quantifier::Exists,
                counting: EdgeCounting::Plain,
                field_contains: FieldContainsWrap::Direct,
                destination: EdgeDestination::WithinNearest,
            });
            Ok(ShapeStep::EnterShape)
        } else {
            Ok(ShapeStep::FinishFrame)
        }
    }

    /// Parse a structural shape and its trailing `where` clause iteratively on an explicit stack.
    pub(super) fn parse_shape(&mut self, policy: FactPolicy) -> Result<ParsedShape, ByteOffset> {
        let mut stack: Vec<ShapeFrame> = Vec::with_capacity(8);
        let mut step = ShapeStep::EnterShape;
        let mut root = loop {
            step = match step {
                ShapeStep::EnterShape => {
                    let pattern = self.parse_shape_head()?;
                    stack.push(ShapeFrame {
                        pattern,
                        pending: PendingSlot::Idle,
                    });
                    ShapeStep::AfterHeader
                }
                ShapeStep::AfterHeader => {
                    let Some(frame) = stack.last_mut() else {
                        return Err(self.offset());
                    };
                    self.step_after_header(frame)?
                }
                ShapeStep::AfterBlockEdge(dest) => {
                    let Some(frame) = stack.last_mut() else {
                        return Err(self.offset());
                    };
                    self.step_after_block_edge(frame, dest)?
                }
                ShapeStep::AfterBlockClose => {
                    let Some(frame) = stack.last_mut() else {
                        return Err(self.offset());
                    };
                    self.after_block_close(frame)?
                }
                ShapeStep::CheckWithin => {
                    let Some(frame) = stack.last_mut() else {
                        return Err(self.offset());
                    };
                    self.step_check_within(frame)?
                }
                ShapeStep::FinishFrame => {
                    let Some(mut frame) = stack.pop() else {
                        return Err(self.offset());
                    };
                    if stack.is_empty() {
                        break frame.pattern;
                    }
                    if self.consume_keyword(words::WHERE).is_ok() {
                        let tail =
                            self.parse_where_clause(&mut frame.pattern, ALLOW_INLINE_FACTS)?;
                        if !tail.conditions.is_empty() || !tail.or_groups.is_empty() {
                            return Err(self.offset());
                        }
                    }
                    let Some(parent) = stack.last_mut() else {
                        return Err(self.offset());
                    };
                    self.deliver_target(parent, frame.pattern)?
                }
            };
        };
        let WhereTail {
            conditions,
            or_groups,
        } = if self.consume_keyword(words::WHERE).is_ok() {
            self.parse_where_clause(&mut root, policy)?
        } else {
            WhereTail {
                conditions: Vec::new(),
                or_groups: Vec::new(),
            }
        };
        Ok(ParsedShape {
            pattern: root,
            conditions,
            or_groups,
        })
    }

    /// Parse a nested shape pattern forbidding clause-level `where` conditions.
    pub(super) fn parse_pattern_tree(&mut self) -> Result<WrittenPattern, ByteOffset> {
        let shape = self.parse_shape(ALLOW_INLINE_FACTS)?;
        if shape.conditions.is_empty() && shape.or_groups.is_empty() {
            Ok(shape.pattern)
        } else {
            Err(self.offset())
        }
    }
}
