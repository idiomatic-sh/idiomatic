//! Iterative stack-based shape and edge parser for `PatternService`.

use super::{PatternService, read_mark, read_space};
use crate::pattern::constants as words;
use crate::pattern::schema::{
    AXIS_KEYWORDS, AllowInlineFacts, CLASS_KEYWORDS, InlineFactPolicy, Punctuation,
};
use crate::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, PatternAxis, PatternEdge, PatternHead, PatternPath,
    Quantifier, WrittenComparison, WrittenOrBranches, WrittenPattern, WrittenSpatialFilter,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};
use instrumentation::Instruments;

/// Whether an edge was opened with `count(...)`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgeCounting {
    /// Plain edge without `count(...)`.
    Plain,
    /// `count(...)` edge expecting a closing `)` and `> N` or `= N` suffix.
    Counted,
}

/// Whether a `field: contains <target>` shorthand wraps the target in a wildcard `Contains` step.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldContainsWrap {
    /// Direct edge target.
    Direct,
    /// Wrap target inside an anonymous `_ { contains <target> }` node.
    Wrapped,
}

/// Which container on a parent `ShapeFrame` receives the next completed `PatternEdge`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgeDestination {
    /// Primary `{ ... }` edge list.
    Primary,
    /// Disjunctive `| { ... }` alternative block at the given index in `edge_alternatives`.
    Alternative(usize),
    /// Trailing `within nearest <target>` edge (no block delimiter or `,` follows).
    WithinNearest,
}

/// Pending edge prefix awaiting its parsed `target` child shape.
struct PendingEdge {
    /// Parsed edge axis.
    axis: PatternAxis,
    /// Parsed edge path modifier.
    through: PatternPath,
    /// Initial quantifier before any `count(...)` suffix update.
    seal: Quantifier,
    /// Whether `count(...)` suffix parsing is required after `target`.
    counting: EdgeCounting,
    /// Whether `field: contains` wrapping applies after `target`.
    field_contains: FieldContainsWrap,
    /// Where on the owning `ShapeFrame` to append the finished edge.
    destination: EdgeDestination,
}

/// Whether a `ShapeFrame` is waiting on a child target shape for an in-progress edge.
enum PendingSlot {
    /// No child frame is currently active above this frame.
    Idle,
    /// Waiting for the child frame to yield the target of this edge.
    Edge(PendingEdge),
}

/// Open `WrittenPattern` frame on the explicit heap parse stack.
struct ShapeFrame {
    /// Partially built pattern node.
    pattern: WrittenPattern,
    /// Pending edge waiting for the child frame above this frame to finish.
    pending: PendingSlot,
}

/// Next transition for the iterative pattern-shape parser state machine.
enum ShapeStep {
    /// Parse the header of a new shape and push its frame onto the stack.
    EnterShape,
    /// Inspect `{ ... }` after the top frame's header.
    AfterHeader,
    /// Continue parsing inside an open `{ ... }` block after finishing one edge (`}` or `,`).
    AfterBlockEdge(EdgeDestination),
    /// After closing a `{ ... }` block, check for `| { ... }` alternatives.
    AfterBlockClose,
    /// Check for an optional `within nearest <target>` suffix.
    CheckWithin,
    /// Parse optional `where`, pop the completed frame, and deliver it to its parent (or return).
    FinishFrame,
}

/// Append a fresh empty edge-alternative block to `frame` and return its index.
fn open_alternative_block(frame: &mut ShapeFrame) -> usize {
    let idx = frame.pattern.edge_alternatives.len();
    frame.pattern.edge_alternatives.push(Vec::new());
    idx
}

/// Store a completed `PatternEdge` on `parent` according to `dest`.
fn store_edge(parent: &mut ShapeFrame, dest: EdgeDestination, edge: PatternEdge) {
    match dest {
        EdgeDestination::Primary | EdgeDestination::WithinNearest => {
            parent.pattern.edges.push(edge);
        }
        EdgeDestination::Alternative(idx) => {
            if let Some(alt) = parent.pattern.edge_alternatives.get_mut(idx) {
                alt.push(edge);
            }
        }
    }
}

impl<T, I> PatternService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    /// A nested shape, optionally prefixed by a capture and element class.
    pub(super) fn read_tree(
        &self,
        cursor: &mut QueryCursor<'_>,
    ) -> Result<WrittenPattern, ByteOffset> {
        let mut conditions = Vec::new();
        let mut or_groups = Vec::new();
        let tree = self.read_shape(cursor, &mut conditions, &mut or_groups, AllowInlineFacts)?;
        if conditions.is_empty() && or_groups.is_empty() {
            Ok(tree)
        } else {
            Err(cursor.position)
        }
    }

    /// Parse the non-recursive header of one shape (`[bind:] [class] head [spatial]`).
    fn read_shape_head(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenPattern, ByteOffset> {
        let saved = *cursor;
        let bind = if let Ok(name) = self.read_name(cursor)
            && read_mark(cursor, Punctuation(':')).is_ok()
        {
            CaptureName::Named(name)
        } else {
            *cursor = saved;
            CaptureName::Anonymous
        };
        let class = CLASS_KEYWORDS
            .iter()
            .find_map(|(kw, kind)| match self.consume_keyword(cursor, *kw) {
                Ok(()) => Some(*kind),
                Err(..) => None,
            })
            .unwrap_or_else(|| {
                let consumed = self.consume_keyword(cursor, words::NODE);
                debug_assert!(
                    consumed.is_ok() || consumed.is_err(),
                    "optional node keyword"
                );
                ElementClass::Node
            });
        let head = if matches!(class, ElementClass::File | ElementClass::Line) {
            PatternHead::Kinds(Vec::new())
        } else if read_mark(cursor, Punctuation('@')).is_ok() {
            PatternHead::Reference(self.read_name(cursor)?)
        } else {
            let complement = self.consume_keyword(cursor, words::EXCEPT).is_ok();
            let kinds = self.read_kind_list(cursor)?;
            if complement {
                PatternHead::Except(kinds)
            } else {
                PatternHead::Kinds(kinds)
            }
        };
        let spatial = self.read_spatial_filter(cursor)?;
        Ok(WrittenPattern {
            bind,
            head,
            class,
            spatial,
            edges: Vec::new(),
            edge_alternatives: Vec::new(),
            properties: Vec::new(),
        })
    }

    /// Parse the prefix of one edge before its target shape.
    fn read_edge_prefix(
        &self,
        cursor: &mut QueryCursor<'_>,
        destination: EdgeDestination,
    ) -> Result<PendingEdge, ByteOffset> {
        let counting = if self.consume_keyword(cursor, words::COUNT).is_ok() {
            EdgeCounting::Counted
        } else {
            EdgeCounting::Plain
        };
        let seal = if counting == EdgeCounting::Counted {
            read_mark(cursor, Punctuation('('))?;
            Quantifier::Exists
        } else if self.consume_keyword(cursor, words::NOT).is_ok() {
            self.consume_keyword(cursor, words::EXISTS)?;
            Quantifier::Absent
        } else if self.consume_keyword(cursor, words::FIRST).is_ok() {
            Quantifier::First
        } else if self.consume_keyword(cursor, words::LAST).is_ok() {
            Quantifier::Last
        } else {
            let consumed = self.consume_keyword(cursor, words::EXISTS);
            debug_assert!(
                consumed.is_ok() || consumed.is_err(),
                "optional exists keyword"
            );
            Quantifier::Exists
        };
        let axis = AXIS_KEYWORDS.iter().find_map(|(kw, axis)| {
            let mut probe = *cursor;
            (self.consume_keyword(&mut probe, *kw).is_ok()
                && !<&str>::from(read_space(&mut probe)).starts_with(':'))
            .then(|| {
                *cursor = probe;
                axis.clone()
            })
        });
        let mut field_contains = FieldContainsWrap::Direct;
        let axis = if let Some(axis) = axis {
            axis
        } else {
            let field = self.read_name(cursor)?;
            read_mark(cursor, Punctuation(':'))?;
            if self.consume_keyword(cursor, words::CONTAINS_SELF).is_ok() {
                PatternAxis::FieldContainsSelf(field)
            } else {
                let mut cprobe = *cursor;
                if self.consume_keyword(&mut cprobe, words::CONTAINS).is_ok()
                    && !<&str>::from(read_space(&mut cprobe))
                        .starts_with([',', '}', ';', '|', '{', ')'])
                {
                    *cursor = cprobe;
                    field_contains = FieldContainsWrap::Wrapped;
                }
                PatternAxis::Field(field)
            }
        };
        let through = self.read_edge_path(cursor)?;
        Ok(PendingEdge {
            axis,
            through,
            seal,
            counting,
            field_contains,
            destination,
        })
    }

    /// Parse the suffix of one edge after its target shape and assemble the `PatternEdge`.
    fn finish_edge(
        &self,
        cursor: &mut QueryCursor<'_>,
        pending: PendingEdge,
        target: WrittenPattern,
    ) -> Result<PatternEdge, ByteOffset> {
        let key = if matches!(pending.axis, PatternAxis::After | PatternAxis::Before)
            && self.consume_keyword(cursor, words::BY).is_ok()
        {
            EdgeKeySpec::By(self.read_name(cursor)?)
        } else {
            EdgeKeySpec::Unkeyed
        };
        let seal = if pending.counting == EdgeCounting::Counted {
            read_mark(cursor, Punctuation(')'))?;
            if read_mark(cursor, Punctuation('>')).is_ok() {
                Quantifier::MoreThan(self.read_number(cursor)?)
            } else {
                read_mark(cursor, Punctuation('='))?;
                Quantifier::Count(self.read_number(cursor)?)
            }
        } else {
            pending.seal
        };
        if pending.field_contains == FieldContainsWrap::Wrapped {
            let wrapped = WrittenPattern {
                bind: CaptureName::Anonymous,
                head: PatternHead::Kinds(vec![WordText::from(words::WILDCARD.0.to_owned())]),
                class: ElementClass::Node,
                spatial: WrittenSpatialFilter::Any,
                properties: Vec::new(),
                edges: vec![PatternEdge {
                    axis: PatternAxis::Contains,
                    through: pending.through,
                    seal: Quantifier::Exists,
                    key: EdgeKeySpec::Unkeyed,
                    target,
                }],
                edge_alternatives: Vec::new(),
            };
            return Ok(PatternEdge {
                axis: pending.axis,
                through: PatternPath::Direct,
                seal,
                key,
                target: wrapped,
            });
        }
        Ok(PatternEdge {
            axis: pending.axis,
            through: pending.through,
            seal,
            key,
            target,
        })
    }

    /// Parse an optional `where` clause on a nested shape, rejecting clause-level conditions.
    fn read_nested_where(
        &self,
        cursor: &mut QueryCursor<'_>,
        pattern: &mut WrittenPattern,
        nested_conditions: &mut Vec<WrittenComparison>,
        nested_or_groups: &mut Vec<WrittenOrBranches>,
    ) -> Result<(), ByteOffset> {
        if self.consume_keyword(cursor, words::WHERE).is_ok() {
            nested_conditions.clear();
            nested_or_groups.clear();
            self.read_where_clause(
                cursor,
                pattern,
                nested_conditions,
                nested_or_groups,
                AllowInlineFacts,
            )?;
            if !nested_conditions.is_empty() || !nested_or_groups.is_empty() {
                return Err(cursor.position);
            }
        }
        Ok(())
    }

    /// Deliver a completed nested target shape to its parent frame and select the next step.
    fn deliver_nested_target(
        &self,
        cursor: &mut QueryCursor<'_>,
        parent: &mut ShapeFrame,
        target: WrittenPattern,
    ) -> Result<ShapeStep, ByteOffset> {
        let PendingSlot::Edge(pending) = core::mem::replace(&mut parent.pending, PendingSlot::Idle)
        else {
            return Err(cursor.position);
        };
        let dest = pending.destination;
        let edge = if dest == EdgeDestination::WithinNearest {
            PatternEdge {
                axis: PatternAxis::Nearest,
                through: PatternPath::Direct,
                seal: Quantifier::Exists,
                key: EdgeKeySpec::Unkeyed,
                target,
            }
        } else {
            self.finish_edge(cursor, pending, target)?
        };
        store_edge(parent, dest, edge);
        if dest == EdgeDestination::WithinNearest {
            Ok(ShapeStep::FinishFrame)
        } else {
            Ok(ShapeStep::AfterBlockEdge(dest))
        }
    }

    /// Inspect `| { ... }` edge alternatives after closing a block on `frame`.
    fn step_after_block_close(
        &self,
        cursor: &mut QueryCursor<'_>,
        frame: &mut ShapeFrame,
    ) -> Result<ShapeStep, ByteOffset> {
        let alt_saved = *cursor;
        if read_mark(cursor, Punctuation('|')).is_ok()
            && read_mark(cursor, Punctuation('{')).is_ok()
        {
            let alt_idx = open_alternative_block(frame);
            if read_mark(cursor, Punctuation('}')).is_ok() {
                return Ok(ShapeStep::AfterBlockClose);
            }
            let pending = self.read_edge_prefix(cursor, EdgeDestination::Alternative(alt_idx))?;
            frame.pending = PendingSlot::Edge(pending);
            return Ok(ShapeStep::EnterShape);
        }
        *cursor = alt_saved;
        Ok(ShapeStep::CheckWithin)
    }

    /// Match-level scalar comparisons may refer to any positive binding.
    pub(super) fn read_shape<P>(
        &self,
        cursor: &mut QueryCursor<'_>,
        conditions: &mut Vec<WrittenComparison>,
        or_groups: &mut Vec<WrittenOrBranches>,
        policy: P,
    ) -> Result<WrittenPattern, ByteOffset>
    where
        P: InlineFactPolicy,
    {
        let mut stack: Vec<ShapeFrame> = Vec::new();
        let mut nested_conditions = Vec::new();
        let mut nested_or_groups = Vec::new();
        let mut step = ShapeStep::EnterShape;
        loop {
            step = match step {
                ShapeStep::EnterShape => {
                    let pattern = self.read_shape_head(cursor)?;
                    stack.push(ShapeFrame {
                        pattern,
                        pending: PendingSlot::Idle,
                    });
                    ShapeStep::AfterHeader
                }
                ShapeStep::AfterHeader => {
                    if read_mark(cursor, Punctuation('{')).is_ok() {
                        if read_mark(cursor, Punctuation('}')).is_ok() {
                            ShapeStep::AfterBlockClose
                        } else {
                            let pending =
                                self.read_edge_prefix(cursor, EdgeDestination::Primary)?;
                            let Some(frame) = stack.last_mut() else {
                                return Err(cursor.position);
                            };
                            frame.pending = PendingSlot::Edge(pending);
                            ShapeStep::EnterShape
                        }
                    } else {
                        ShapeStep::CheckWithin
                    }
                }
                ShapeStep::AfterBlockEdge(dest) => {
                    if read_mark(cursor, Punctuation('}')).is_ok() {
                        ShapeStep::AfterBlockClose
                    } else {
                        read_mark(cursor, Punctuation(','))?;
                        let pending = self.read_edge_prefix(cursor, dest)?;
                        let Some(frame) = stack.last_mut() else {
                            return Err(cursor.position);
                        };
                        frame.pending = PendingSlot::Edge(pending);
                        ShapeStep::EnterShape
                    }
                }
                ShapeStep::AfterBlockClose => {
                    let Some(frame) = stack.last_mut() else {
                        return Err(cursor.position);
                    };
                    self.step_after_block_close(cursor, frame)?
                }
                ShapeStep::CheckWithin => {
                    if self.consume_keyword(cursor, words::WITHIN).is_ok() {
                        self.consume_keyword(cursor, words::NEAREST)?;
                        let Some(frame) = stack.last_mut() else {
                            return Err(cursor.position);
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
                        return Err(cursor.position);
                    };
                    if stack.is_empty() {
                        if self.consume_keyword(cursor, words::WHERE).is_ok() {
                            self.read_where_clause(
                                cursor,
                                &mut frame.pattern,
                                conditions,
                                or_groups,
                                policy,
                            )?;
                        }
                        return Ok(frame.pattern);
                    }
                    self.read_nested_where(
                        cursor,
                        &mut frame.pattern,
                        &mut nested_conditions,
                        &mut nested_or_groups,
                    )?;
                    let Some(parent) = stack.last_mut() else {
                        return Err(cursor.position);
                    };
                    self.deliver_nested_target(cursor, parent, frame.pattern)?
                }
            };
        }
    }
}
