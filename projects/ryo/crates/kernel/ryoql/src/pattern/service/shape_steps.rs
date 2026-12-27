//! Single-node AST parsing steps and frame transitions for the iterative shape parser.

use super::cursor::{ParseCursor, WhereAccumulator};
use crate::pattern::constants as words;
use crate::pattern::schema::{AXIS_KEYWORDS, AllowInlineFacts, CLASS_KEYWORDS, Punctuation};
use crate::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, PatternAxis, PatternEdge, PatternHead, PatternPath,
    Quantifier, WrittenComparison, WrittenOrBranches, WrittenPattern, WrittenSpatialFilter,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};

/// Whether an edge was opened with `count(...)`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeCounting {
    /// Plain edge without `count(...)`.
    Plain,
    /// `count(...)` edge expecting a closing `)` and `> N` or `= N` suffix.
    Counted,
}

/// Whether a `field: contains <target>` shorthand wraps the target in a wildcard `Contains` step.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldContainsWrap {
    /// Direct edge target.
    Direct,
    /// Wrap target inside an anonymous `_ { contains <target> }` node.
    Wrapped,
}

/// Which container on a parent `ShapeFrame` receives the next completed `PatternEdge`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeDestination {
    /// Primary `{ ... }` edge list.
    Primary,
    /// Disjunctive `| { ... }` alternative block at the given index in `edge_alternatives`.
    Alternative(usize),
    /// Trailing `within nearest <target>` edge (no block delimiter or `,` follows).
    WithinNearest,
}

/// Pending edge prefix awaiting its parsed `target` child shape.
pub(super) struct PendingEdge {
    /// Parsed edge axis.
    pub(super) axis: PatternAxis,
    /// Parsed edge path modifier.
    pub(super) through: PatternPath,
    /// Initial quantifier before any `count(...)` suffix update.
    pub(super) seal: Quantifier,
    /// Whether `count(...)` suffix parsing is required after `target`.
    pub(super) counting: EdgeCounting,
    /// Whether `field: contains` wrapping applies after `target`.
    pub(super) field_contains: FieldContainsWrap,
    /// Where on the owning `ShapeFrame` to append the finished edge.
    pub(super) destination: EdgeDestination,
}

/// Whether a `ShapeFrame` is waiting on a child target shape for an in-progress edge.
pub(super) enum PendingSlot {
    /// No child frame is currently active above this frame.
    Idle,
    /// Waiting for the child frame to yield the target of this edge.
    Edge(PendingEdge),
}

/// Open `WrittenPattern` frame on the explicit heap parse stack.
pub(super) struct ShapeFrame {
    /// Partially built pattern node.
    pub(super) pattern: WrittenPattern,
    /// Pending edge waiting for the child frame above this frame to finish.
    pub(super) pending: PendingSlot,
}

/// Next transition for the iterative pattern-shape parser state machine.
pub(super) enum ShapeStep {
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

/// Complete parsed shape together with any clause-level `where` conditions and disjunctions.
pub(super) struct ParsedShape {
    /// Root structural pattern.
    pub(super) pattern: WrittenPattern,
    /// Clause-level `where` conjunctions.
    pub(super) conditions: Vec<WrittenComparison>,
    /// Clause-level parenthesized `where (... or ...)` groups.
    pub(super) or_groups: Vec<WrittenOrBranches>,
}

/// Parse the non-recursive header of one shape (`[bind:] [class] head [spatial]`).
pub(super) fn read_shape_head<T>(
    input: &mut ParseCursor<'_, '_, T>,
) -> Result<WrittenPattern, ByteOffset>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    let saved = input.cursor;
    let bind = if let Ok(name) = input.name()
        && input.mark(Punctuation(':')).is_ok()
    {
        CaptureName::Named(name)
    } else {
        input.cursor = saved;
        CaptureName::Anonymous
    };
    let class = CLASS_KEYWORDS
        .iter()
        .find_map(|(kw, kind)| match input.keyword(*kw) {
            Ok(()) => Some(*kind),
            Err(..) => None,
        })
        .unwrap_or_else(|| {
            let consumed = input.keyword(words::NODE);
            debug_assert!(
                consumed.is_ok() || consumed.is_err(),
                "optional node keyword"
            );
            ElementClass::Node
        });
    let head = if matches!(class, ElementClass::File | ElementClass::Line) {
        PatternHead::Kinds(Vec::new())
    } else if input.mark(Punctuation('@')).is_ok() {
        PatternHead::Reference(input.name()?)
    } else {
        let complement = input.keyword(words::EXCEPT).is_ok();
        let kinds = input.kind_list()?;
        if complement {
            PatternHead::Except(kinds)
        } else {
            PatternHead::Kinds(kinds)
        }
    };
    let spatial = input.spatial_filter()?;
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
pub(super) fn read_edge_prefix<T>(
    input: &mut ParseCursor<'_, '_, T>,
    destination: EdgeDestination,
) -> Result<PendingEdge, ByteOffset>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    let counting = if input.keyword(words::COUNT).is_ok() {
        EdgeCounting::Counted
    } else {
        EdgeCounting::Plain
    };
    let seal = if counting == EdgeCounting::Counted {
        input.mark(Punctuation('('))?;
        Quantifier::Exists
    } else if input.keyword(words::NOT).is_ok() {
        input.keyword(words::EXISTS)?;
        Quantifier::Absent
    } else if input.keyword(words::FIRST).is_ok() {
        Quantifier::First
    } else if input.keyword(words::LAST).is_ok() {
        Quantifier::Last
    } else {
        let consumed = input.keyword(words::EXISTS);
        debug_assert!(
            consumed.is_ok() || consumed.is_err(),
            "optional exists keyword"
        );
        Quantifier::Exists
    };
    let axis = AXIS_KEYWORDS.iter().find_map(|(kw, axis)| {
        let mut probe = ParseCursor {
            cursor: input.cursor,
            tokens: input.tokens,
        };
        (probe.keyword(*kw).is_ok() && !<&str>::from(probe.space()).starts_with(':')).then(|| {
            input.cursor = probe.cursor;
            axis.clone()
        })
    });
    let mut field_contains = FieldContainsWrap::Direct;
    let axis = if let Some(axis) = axis {
        axis
    } else {
        let field = input.name()?;
        input.mark(Punctuation(':'))?;
        if input.keyword(words::CONTAINS_SELF).is_ok() {
            PatternAxis::FieldContainsSelf(field)
        } else {
            let mut cprobe = ParseCursor {
                cursor: input.cursor,
                tokens: input.tokens,
            };
            if cprobe.keyword(words::CONTAINS).is_ok()
                && !<&str>::from(cprobe.space()).starts_with([',', '}', ';', '|', '{', ')'])
            {
                input.cursor = cprobe.cursor;
                field_contains = FieldContainsWrap::Wrapped;
            }
            PatternAxis::Field(field)
        }
    };
    let through = input.edge_path()?;
    Ok(PendingEdge {
        axis,
        through,
        seal,
        counting,
        field_contains,
        destination,
    })
}

impl PendingEdge {
    /// Parse the suffix of one edge after its target shape and assemble the `PatternEdge`.
    fn finish<T>(
        self,
        input: &mut ParseCursor<'_, '_, T>,
        target: WrittenPattern,
    ) -> Result<PatternEdge, ByteOffset>
    where
        T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
    {
        let key = if matches!(self.axis, PatternAxis::After | PatternAxis::Before)
            && input.keyword(words::BY).is_ok()
        {
            EdgeKeySpec::By(input.name()?)
        } else {
            EdgeKeySpec::Unkeyed
        };
        let seal = if self.counting == EdgeCounting::Counted {
            input.mark(Punctuation(')'))?;
            if input.mark(Punctuation('>')).is_ok() {
                Quantifier::MoreThan(input.number()?)
            } else {
                input.mark(Punctuation('='))?;
                Quantifier::Count(input.number()?)
            }
        } else {
            self.seal
        };
        if self.field_contains == FieldContainsWrap::Wrapped {
            let wrapped = WrittenPattern {
                bind: CaptureName::Anonymous,
                head: PatternHead::Kinds(vec![WordText::from(words::WILDCARD.0.to_owned())]),
                class: ElementClass::Node,
                spatial: WrittenSpatialFilter::Any,
                properties: Vec::new(),
                edges: vec![PatternEdge {
                    axis: PatternAxis::Contains,
                    through: self.through,
                    seal: Quantifier::Exists,
                    key: EdgeKeySpec::Unkeyed,
                    target,
                }],
                edge_alternatives: Vec::new(),
            };
            return Ok(PatternEdge {
                axis: self.axis,
                through: PatternPath::Direct,
                seal,
                key,
                target: wrapped,
            });
        }
        Ok(PatternEdge {
            axis: self.axis,
            through: self.through,
            seal,
            key,
            target,
        })
    }
}

impl ShapeFrame {
    /// Parse an optional `where` clause on a nested shape, rejecting clause-level conditions.
    pub(super) fn read_nested_where<T>(
        &mut self,
        input: &mut ParseCursor<'_, '_, T>,
    ) -> Result<(), ByteOffset>
    where
        T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
    {
        if input.keyword(words::WHERE).is_ok() {
            let mut conditions = Vec::new();
            let mut or_groups = Vec::new();
            let mut acc = WhereAccumulator {
                tree: &mut self.pattern,
                conditions: &mut conditions,
                or_groups: &mut or_groups,
            };
            input.where_clause(&mut acc, AllowInlineFacts)?;
            if !conditions.is_empty() || !or_groups.is_empty() {
                return Err(input.offset());
            }
        }
        Ok(())
    }

    /// Store a completed `PatternEdge` on `self` according to `dest`.
    fn store_edge(&mut self, dest: EdgeDestination, edge: PatternEdge) {
        match dest {
            EdgeDestination::Primary | EdgeDestination::WithinNearest => {
                self.pattern.edges.push(edge);
            }
            EdgeDestination::Alternative(idx) => {
                if let Some(alt) = self.pattern.edge_alternatives.get_mut(idx) {
                    alt.push(edge);
                }
            }
        }
    }

    /// Deliver a completed nested target shape to `self` and select the next step.
    pub(super) fn deliver_nested_target<T>(
        &mut self,
        input: &mut ParseCursor<'_, '_, T>,
        target: WrittenPattern,
    ) -> Result<ShapeStep, ByteOffset>
    where
        T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
    {
        let PendingSlot::Edge(pending) = core::mem::replace(&mut self.pending, PendingSlot::Idle)
        else {
            return Err(input.offset());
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
            pending.finish(input, target)?
        };
        self.store_edge(dest, edge);
        if dest == EdgeDestination::WithinNearest {
            Ok(ShapeStep::FinishFrame)
        } else {
            Ok(ShapeStep::AfterBlockEdge(dest))
        }
    }

    /// Inspect `| { ... }` edge alternatives after closing a block on `self`.
    pub(super) fn step_after_block_close<T>(
        &mut self,
        input: &mut ParseCursor<'_, '_, T>,
    ) -> Result<ShapeStep, ByteOffset>
    where
        T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
    {
        let alt_saved = input.cursor;
        if input.mark(Punctuation('|')).is_ok() && input.mark(Punctuation('{')).is_ok() {
            let alt_idx = self.pattern.edge_alternatives.len();
            self.pattern.edge_alternatives.push(Vec::new());
            if input.mark(Punctuation('}')).is_ok() {
                return Ok(ShapeStep::AfterBlockClose);
            }
            let pending = read_edge_prefix(input, EdgeDestination::Alternative(alt_idx))?;
            self.pending = PendingSlot::Edge(pending);
            return Ok(ShapeStep::EnterShape);
        }
        input.cursor = alt_saved;
        Ok(ShapeStep::CheckWithin)
    }
}
