//! Single-step parsers for shape headers, edges, wrapper steps, and `where` blocks.

use super::super::types::{
    EdgeCounting, EdgeDestination, FieldContainsWrap, ParseStream, PendingEdge, PendingSlot,
    ShapeFrame, ShapeStep, WhereTail,
};
use crate::pattern::constants as words;
use crate::pattern::schema::{
    ALLOW_INLINE_FACTS, AXIS_KEYWORDS, BranchBoundary, CLASS_KEYWORDS, CaptureSeen, FactPolicy,
    PolicyDecision, Punctuation,
};
use crate::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, NodeProperty, PatternAxis, PatternEdge, PatternHead,
    PatternPath, Quantifier, WrapperStep, WrittenPattern, WrittenSpatialFilter,
    WrittenWrapperField,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};
use std::mem;

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse one or more names separated by `sep`.
    fn parse_names(&mut self, sep: Punctuation) -> Result<Vec<WordText>, ByteOffset> {
        let mut items = vec![self.consume_name()?];
        while self.consume_mark(sep).is_ok() {
            items.push(self.consume_name()?);
        }
        Ok(items)
    }

    /// Classify the token following `|` inside a kind list without advancing the cursor.
    fn classify_bar_boundary(&self) -> BranchBoundary {
        let mut probe = ParseStream {
            cursor: self.cursor,
            tokens: self.tokens,
        };
        let rest = <&str>::from(probe.trim_space());
        if rest.starts_with(['@', '{']) {
            return BranchBoundary::NewBranch;
        }
        if probe.consume_keyword(words::NODE).is_ok()
            || probe.consume_keyword(words::EXCEPT).is_ok()
            || probe.consume_keyword(words::TOKEN).is_ok()
            || probe.consume_keyword(words::ELEMENT).is_ok()
            || probe.consume_keyword(words::FILE).is_ok()
            || probe.consume_keyword(words::LINE_CLASS).is_ok()
        {
            return BranchBoundary::NewBranch;
        }
        let mut bind_probe = ParseStream {
            cursor: self.cursor,
            tokens: self.tokens,
        };
        if bind_probe.consume_name().is_ok() && bind_probe.consume_mark(Punctuation(':')).is_ok() {
            return BranchBoundary::NewBranch;
        }
        BranchBoundary::KindAlternative
    }

    /// Parse one or more kind names separated by `|`, stopping before a new disjunctive branch.
    fn parse_kind_list(&mut self) -> Result<Vec<WordText>, ByteOffset> {
        let mut items = vec![self.consume_name()?];
        loop {
            let saved = self.cursor;
            if self.consume_mark(Punctuation('|')).is_err() {
                break;
            }
            if self.classify_bar_boundary() == BranchBoundary::NewBranch {
                self.cursor = saved;
                break;
            }
            items.push(self.consume_name()?);
        }
        Ok(items)
    }

    /// Parse an optional `outside(...)` or `inside(...)` spatial containment filter.
    fn parse_spatial_filter(&mut self) -> Result<WrittenSpatialFilter, ByteOffset> {
        if self.consume_keyword(words::OUTSIDE).is_ok() {
            self.consume_mark(Punctuation('('))?;
            let kinds = self.parse_names(Punctuation(','))?;
            self.consume_mark(Punctuation(')'))?;
            Ok(WrittenSpatialFilter::Outside(kinds))
        } else if self.consume_keyword(words::INSIDE).is_ok() {
            self.consume_mark(Punctuation('('))?;
            let kinds = self.parse_names(Punctuation(','))?;
            self.consume_mark(Punctuation(')'))?;
            Ok(WrittenSpatialFilter::Inside(kinds))
        } else {
            Ok(WrittenSpatialFilter::Any)
        }
    }

    /// Parse an optional `through(step)*` or `outside(k1 | ...)` edge path modifier.
    fn parse_edge_path(&mut self) -> Result<PatternPath, ByteOffset> {
        if self.consume_keyword(words::THROUGH).is_ok() {
            self.consume_mark(Punctuation('('))?;
            let step = self.consume_name()?;
            self.consume_mark(Punctuation(')'))?;
            self.consume_mark(Punctuation('*'))?;
            Ok(PatternPath::Through(step))
        } else if self.consume_keyword(words::OUTSIDE).is_ok() {
            self.consume_mark(Punctuation('('))?;
            let stops = self.parse_names(Punctuation('|'))?;
            self.consume_mark(Punctuation(')'))?;
            Ok(PatternPath::Outside(stops))
        } else {
            Ok(PatternPath::Direct)
        }
    }

    /// Parse a single branch of a `step` declaration (`[bind:] Kind.(field | _) [where ...]`).
    pub(super) fn parse_step_branch(&mut self) -> Result<WrapperStep, ByteOffset> {
        let saved = self.cursor;
        let bind = if let Ok(name) = self.consume_name()
            && self.consume_mark(Punctuation(':')).is_ok()
        {
            CaptureName::Named(name)
        } else {
            self.cursor = saved;
            CaptureName::Anonymous
        };
        let kind = self.consume_name()?;
        self.consume_mark(Punctuation('.'))?;
        let field = if self.consume_keyword(words::WILDCARD).is_ok() {
            WrittenWrapperField::Any
        } else {
            WrittenWrapperField::Named(self.consume_name()?)
        };
        let mut properties = Vec::new();
        if self.consume_keyword(words::WHERE).is_ok() {
            let CaptureName::Named(expected) = bind else {
                return Err(self.offset());
            };
            properties.reserve(2);
            loop {
                if self.consume_name()? != expected {
                    return Err(self.offset());
                }
                self.consume_mark(Punctuation('.'))?;
                properties.push(self.parse_property(ALLOW_INLINE_FACTS)?);
                if self.consume_keyword(words::AND).is_err() {
                    break;
                }
            }
        }
        Ok(WrapperStep {
            kind,
            field,
            properties,
        })
    }

    /// Parse one `where` conjunction list into inline `tree.properties` and returned clause tails.
    pub(super) fn parse_where_clause(
        &mut self,
        tree: &mut WrittenPattern,
        policy: FactPolicy,
    ) -> Result<WhereTail, ByteOffset> {
        let mut conditions = Vec::with_capacity(2);
        let mut or_groups = Vec::with_capacity(1);
        let mut capture_seen = if tree
            .properties
            .iter()
            .any(|prop| matches!(prop, NodeProperty::Capture(_)))
        {
            CaptureSeen::Present
        } else {
            CaptureSeen::Absent
        };
        loop {
            let post_capture = policy.stop_after_capture == PolicyDecision::Permit
                && capture_seen == CaptureSeen::Present;
            let saved = self.cursor;
            if !post_capture
                && let Ok(name) = self.consume_name()
                && CaptureName::Named(name) == tree.bind
                && self.consume_mark(Punctuation('.')).is_ok()
                && let Ok(property) = self.parse_property(policy)
                && !<&str>::from(self.trim_space()).starts_with(['.', '+', '-', '('])
            {
                if matches!(property, NodeProperty::Capture(_)) {
                    capture_seen = CaptureSeen::Present;
                }
                tree.properties.push(property);
            } else {
                self.cursor = saved;
                if self.consume_mark(Punctuation('(')).is_ok()
                    && let Ok(branches) = self.parse_or_group()
                {
                    or_groups.push(branches);
                } else {
                    self.cursor = saved;
                    conditions.push(self.parse_comparison()?);
                }
            }
            if self.consume_keyword(words::AND).is_err() {
                break;
            }
        }
        Ok(WhereTail {
            conditions,
            or_groups,
        })
    }

    /// Parse the non-recursive header of one shape (`[bind:] [class] head [spatial]`).
    pub(super) fn parse_shape_head(&mut self) -> Result<WrittenPattern, ByteOffset> {
        let saved = self.cursor;
        let bind = if let Ok(name) = self.consume_name()
            && self.consume_mark(Punctuation(':')).is_ok()
        {
            CaptureName::Named(name)
        } else {
            self.cursor = saved;
            CaptureName::Anonymous
        };
        let class = CLASS_KEYWORDS
            .iter()
            .find_map(|(kw, kind)| match self.consume_keyword(*kw) {
                Ok(()) => Some(*kind),
                Err(..) => None,
            })
            .unwrap_or_else(|| {
                let consumed = self.consume_keyword(words::NODE);
                debug_assert!(
                    consumed.is_ok() || consumed.is_err(),
                    "optional node keyword"
                );
                ElementClass::Node
            });
        let head = if matches!(class, ElementClass::File | ElementClass::Line) {
            PatternHead::Kinds(Vec::new())
        } else if self.consume_mark(Punctuation('@')).is_ok() {
            PatternHead::Reference(self.consume_name()?)
        } else {
            let complement = self.consume_keyword(words::EXCEPT).is_ok();
            let kinds = self.parse_kind_list()?;
            if complement {
                PatternHead::Except(kinds)
            } else {
                PatternHead::Kinds(kinds)
            }
        };
        let spatial = self.parse_spatial_filter()?;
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
    pub(super) fn parse_edge_prefix(
        &mut self,
        destination: EdgeDestination,
    ) -> Result<PendingEdge, ByteOffset> {
        let counting = if self.consume_keyword(words::COUNT).is_ok() {
            EdgeCounting::Counted
        } else {
            EdgeCounting::Plain
        };
        let seal = if counting == EdgeCounting::Counted {
            self.consume_mark(Punctuation('('))?;
            Quantifier::Exists
        } else if self.consume_keyword(words::NOT).is_ok() {
            self.consume_keyword(words::EXISTS)?;
            Quantifier::Absent
        } else if self.consume_keyword(words::FIRST).is_ok() {
            Quantifier::First
        } else if self.consume_keyword(words::LAST).is_ok() {
            Quantifier::Last
        } else {
            let consumed = self.consume_keyword(words::EXISTS);
            debug_assert!(
                consumed.is_ok() || consumed.is_err(),
                "optional exists keyword"
            );
            Quantifier::Exists
        };
        let axis = AXIS_KEYWORDS.iter().find_map(|(kw, axis)| {
            let saved = self.cursor;
            if self.consume_keyword(*kw).is_ok()
                && !<&str>::from(self.trim_space()).starts_with(':')
            {
                Some(axis.clone())
            } else {
                self.cursor = saved;
                None
            }
        });
        let mut field_contains = FieldContainsWrap::Direct;
        let axis = if let Some(axis) = axis {
            axis
        } else {
            let field = self.consume_name()?;
            self.consume_mark(Punctuation(':'))?;
            if self.consume_keyword(words::CONTAINS_SELF).is_ok() {
                PatternAxis::FieldContainsSelf(field)
            } else {
                let c_saved = self.cursor;
                if self.consume_keyword(words::CONTAINS).is_ok()
                    && !<&str>::from(self.trim_space()).starts_with([',', '}', ';', '|', '{', ')'])
                {
                    field_contains = FieldContainsWrap::Wrapped;
                } else {
                    self.cursor = c_saved;
                }
                PatternAxis::Field(field)
            }
        };
        let through = self.parse_edge_path()?;
        Ok(PendingEdge {
            axis,
            through,
            seal,
            counting,
            field_contains,
            destination,
        })
    }

    /// Assemble a completed `PatternEdge` from a `PendingEdge`, its target, and any trailing suffix.
    fn finish_edge(
        &mut self,
        pending: PendingEdge,
        target: WrittenPattern,
    ) -> Result<PatternEdge, ByteOffset> {
        let key = if matches!(pending.axis, PatternAxis::After | PatternAxis::Before)
            && self.consume_keyword(words::BY).is_ok()
        {
            EdgeKeySpec::By(self.consume_name()?)
        } else {
            EdgeKeySpec::Unkeyed
        };
        let seal = if pending.counting == EdgeCounting::Counted {
            self.consume_mark(Punctuation(')'))?;
            if self.consume_mark(Punctuation('>')).is_ok() {
                Quantifier::MoreThan(self.consume_number()?)
            } else {
                self.consume_mark(Punctuation('='))?;
                Quantifier::Count(self.consume_number()?)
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

    /// Deliver a completed nested target shape to its parent frame and select the next step.
    pub(super) fn deliver_target(
        &mut self,
        parent: &mut ShapeFrame,
        target: WrittenPattern,
    ) -> Result<ShapeStep, ByteOffset> {
        let PendingSlot::Edge(pending) = mem::replace(&mut parent.pending, PendingSlot::Idle)
        else {
            return Err(self.offset());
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
            self.finish_edge(pending, target)?
        };
        match dest {
            EdgeDestination::Primary | EdgeDestination::WithinNearest => {
                parent.pattern.edges.push(edge);
            }
            EdgeDestination::Alternative(idx) => {
                if let Some(alt) = parent.pattern.edge_alternatives.get_mut(usize::from(idx)) {
                    alt.push(edge);
                }
            }
        }
        if dest == EdgeDestination::WithinNearest {
            Ok(ShapeStep::FinishFrame)
        } else {
            Ok(ShapeStep::AfterBlockEdge(dest))
        }
    }

    /// Check for `| { ... }` edge alternatives after closing a `{ ... }` edge block.
    pub(super) fn after_block_close(
        &mut self,
        frame: &mut ShapeFrame,
    ) -> Result<ShapeStep, ByteOffset> {
        let alt_saved = self.cursor;
        if self.consume_mark(Punctuation('|')).is_ok()
            && self.consume_mark(Punctuation('{')).is_ok()
        {
            let alt_idx = frame.pattern.edge_alternatives.len().into();
            frame.pattern.edge_alternatives.push(Vec::new());
            if self.consume_mark(Punctuation('}')).is_ok() {
                return Ok(ShapeStep::AfterBlockClose);
            }
            let pending = self.parse_edge_prefix(EdgeDestination::Alternative(alt_idx))?;
            frame.pending = PendingSlot::Edge(pending);
            return Ok(ShapeStep::EnterShape);
        }
        self.cursor = alt_saved;
        Ok(ShapeStep::CheckWithin)
    }
}
