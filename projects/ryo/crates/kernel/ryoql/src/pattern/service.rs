//! Recursive descent over the shared RyoQL token reader.

use super::concepts::clauses::schema::{
    ParsedConstValue, ParsedProjection, ParsedSuppression,
};
use super::concepts::expressions::schema::{ParsedComparison, ParsedOrGroup, ParsedProperty};
use super::constants::{self as words, Terminal};
use super::interface::PatternServicePort;
use super::schema::{
    AXIS_KEYWORDS, BranchBoundary, BuiltClauseExtent, CLASS_KEYWORDS, ClauseOutput, ConsumedEnd,
    ConsumedMark, DeclarationKind, InlineFactMode, Punctuation, TrimmedSpace,
};
use super::types::{
    CaptureName, ConstDefinition, EdgeKeySpec, ElementClass, MatchRule, NodeProperty, PatternAxis,
    PatternDefinition, PatternEdge, PatternError, PatternHead, PatternLibrary, PatternPath,
    Quantifier, StepDefinition, WrapperStep, WrittenClause, WrittenComparison, WrittenOrBranches,
    WrittenPattern, WrittenSpatialFilter, WrittenWrapperField,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, QueryView, WordText};
use instrumentation::Instruments;
use ryo_relations::cells::types::Integer;

/// Configured structural grammar.
pub(super) struct PatternService<T, I> {
    /// Shared lexical grammar.
    tokens: T,
    /// Imported declarations.
    library: PatternLibrary,
    /// Parser measurements.
    instruments: I,
}

impl<T, I> PatternService<T, I>
where
    I: Instruments,
{
    /// Bind the selected parser dependencies and instrumentation.
    pub(super) const fn new(tokens: T, library: PatternLibrary, instruments: I) -> Self {
        Self {
            tokens,
            library,
            instruments,
        }
    }
}

impl<T, I> PatternServicePort for PatternService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    fn parse(&self, source: QueryView<'_>) -> Result<MatchRule, PatternError> {
        self.instruments.measure(module_path!().into(), || {
            let mut cursor = QueryCursor::from(<&str>::from(source));
            self.read_rule(&mut cursor)
        })
    }
}

/// Advance past leading whitespace and return the remaining query view.
fn read_space<'i>(cursor: &mut QueryCursor<'i>) -> QueryView<'i> {
    TrimmedSpace::from(cursor).0
}

/// Consume a single required punctuation character or fail at the current offset.
fn read_mark(cursor: &mut QueryCursor<'_>, mark: Punctuation) -> Result<(), ByteOffset> {
    ConsumedMark::try_from((cursor, mark)).map(|ConsumedMark| ())
}

impl<T, I> PatternService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    /// Match a whole reserved word without consuming an identifier prefix.
    fn consume_keyword(
        &self,
        cursor: &mut QueryCursor<'_>,
        expected: Terminal,
    ) -> Result<(), ByteOffset> {
        drop(TrimmedSpace::from(&mut *cursor));
        let mut probe = *cursor;
        let Ok(word) = self.tokens.word(&mut probe) else {
            return Err(cursor.position);
        };
        if word.0 != expected.0 {
            return Err(cursor.position);
        }
        *cursor = probe;
        Ok(())
    }

    /// Retain a written identifier or quoted name.
    fn read_name(&self, cursor: &mut QueryCursor<'_>) -> Result<WordText, ByteOffset> {
        drop(TrimmedSpace::from(&mut *cursor));
        match self.tokens.name_or_string(cursor) {
            Ok(word) => Ok(WordText(word.0.into())),
            Err(..) => Err(cursor.position),
        }
    }

    /// Bound nonnegative count or line.
    fn read_number(&self, cursor: &mut QueryCursor<'_>) -> Result<Integer, ByteOffset> {
        drop(TrimmedSpace::from(&mut *cursor));
        match self.tokens.number(cursor) {
            Ok(value) => Ok(value),
            Err(..) => Err(cursor.position),
        }
    }

    /// A nested shape, optionally prefixed by a capture and element class.
    fn read_tree(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenPattern, ByteOffset> {
        let mut conditions = Vec::new();
        let mut or_groups = Vec::new();
        let tree = self.read_shape(
            cursor,
            &mut conditions,
            &mut or_groups,
            InlineFactMode::Allowed,
        )?;
        if conditions.is_empty() && or_groups.is_empty() {
            Ok(tree)
        } else {
            Err(cursor.position)
        }
    }

    /// Peek past `|` to decide whether it begins a new disjunctive pattern branch or another kind.
    fn classify_bar_boundary(&self, cursor: &QueryCursor<'_>) -> BranchBoundary {
        let mut probe = *cursor;
        let rest = <&str>::from(read_space(&mut probe));
        if rest.starts_with(['@', '{']) {
            return BranchBoundary::NewBranch;
        }
        if self.consume_keyword(&mut probe, words::NODE).is_ok()
            || self.consume_keyword(&mut probe, words::EXCEPT).is_ok()
            || CLASS_KEYWORDS
                .iter()
                .any(|(kw, _)| self.consume_keyword(&mut probe, *kw).is_ok())
        {
            return BranchBoundary::NewBranch;
        }
        let mut bind_probe = *cursor;
        if self.read_name(&mut bind_probe).is_ok()
            && read_mark(&mut bind_probe, Punctuation(':')).is_ok()
        {
            return BranchBoundary::NewBranch;
        }
        BranchBoundary::KindAlternative
    }

    /// Read one or more kind names separated by `|`, stopping before a new disjunctive branch.
    fn read_kind_list(&self, cursor: &mut QueryCursor<'_>) -> Result<Vec<WordText>, ByteOffset> {
        let mut items = vec![self.read_name(cursor)?];
        loop {
            let saved = *cursor;
            if read_mark(cursor, Punctuation('|')).is_err() {
                break;
            }
            if self.classify_bar_boundary(cursor) == BranchBoundary::NewBranch {
                *cursor = saved;
                break;
            }
            items.push(self.read_name(cursor)?);
        }
        Ok(items)
    }

    /// Read the body of a `{ edge1, edge2, ... }` block after `{` has been consumed.
    fn read_edge_block(&self, cursor: &mut QueryCursor<'_>) -> Result<Vec<PatternEdge>, ByteOffset> {
        let mut edges = Vec::new();
        if read_mark(cursor, Punctuation('}')).is_ok() {
            return Ok(edges);
        }
        loop {
            edges.push(self.read_edge(cursor)?);
            if read_mark(cursor, Punctuation('}')).is_ok() {
                break;
            }
            read_mark(cursor, Punctuation(','))?;
        }
        Ok(edges)
    }

    /// Read optional `outside(k1, ...)` or `inside(k1, ...)` spatial containment filter.
    fn read_spatial_filter(
        &self,
        cursor: &mut QueryCursor<'_>,
    ) -> Result<WrittenSpatialFilter, ByteOffset> {
        if self.consume_keyword(cursor, words::OUTSIDE).is_ok() {
            read_mark(cursor, Punctuation('('))?;
            let kinds = self.read_names(cursor, Punctuation(','))?;
            read_mark(cursor, Punctuation(')'))?;
            Ok(WrittenSpatialFilter::Outside(kinds))
        } else if self.consume_keyword(cursor, words::INSIDE).is_ok() {
            read_mark(cursor, Punctuation('('))?;
            let kinds = self.read_names(cursor, Punctuation(','))?;
            read_mark(cursor, Punctuation(')'))?;
            Ok(WrittenSpatialFilter::Inside(kinds))
        } else {
            Ok(WrittenSpatialFilter::Any)
        }
    }

    /// Read the `where` conjunction list attached to a shape.
    fn read_where_clause(
        &self,
        cursor: &mut QueryCursor<'_>,
        tree: &mut WrittenPattern,
        conditions: &mut Vec<WrittenComparison>,
        or_groups: &mut Vec<WrittenOrBranches>,
        inline_facts: InlineFactMode,
    ) -> Result<(), ByteOffset> {
        loop {
            let post_capture = inline_facts == InlineFactMode::ClauseOnly
                && tree
                    .properties
                    .iter()
                    .any(|prop| matches!(prop, NodeProperty::Capture(_)));
            let mut local = *cursor;
            if !post_capture
                && let Ok(name) = self.read_name(&mut local)
                && CaptureName::Named(name) == tree.bind
                && read_mark(&mut local, Punctuation('.')).is_ok()
                && let Ok(ParsedProperty(property)) =
                    ParsedProperty::try_from((&mut local, &self.tokens, inline_facts))
                && !<&str>::from(read_space(&mut local)).starts_with(['.', '+', '-', '('])
            {
                *cursor = local;
                tree.properties.push(property);
            } else {
                let mut group_probe = *cursor;
                if read_mark(&mut group_probe, Punctuation('(')).is_ok()
                    && let Ok(ParsedOrGroup(branches)) =
                        ParsedOrGroup::try_from((&mut group_probe, &self.tokens))
                {
                    *cursor = group_probe;
                    or_groups.push(branches);
                } else {
                    conditions.push(ParsedComparison::try_from((&mut *cursor, &self.tokens))?.0);
                }
            }
            if self.consume_keyword(cursor, words::AND).is_err() {
                break;
            }
        }
        Ok(())
    }

    /// Match-level scalar comparisons may refer to any positive binding.
    fn read_shape(
        &self,
        cursor: &mut QueryCursor<'_>,
        conditions: &mut Vec<WrittenComparison>,
        or_groups: &mut Vec<WrittenOrBranches>,
        inline_facts: InlineFactMode,
    ) -> Result<WrittenPattern, ByteOffset> {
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
                debug_assert!(consumed.is_ok() || consumed.is_err(), "optional node keyword");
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
        let mut edges = Vec::new();
        let mut edge_alternatives = Vec::new();
        if read_mark(cursor, Punctuation('{')).is_ok() {
            edges = self.read_edge_block(cursor)?;
            loop {
                let alt_saved = *cursor;
                if read_mark(cursor, Punctuation('|')).is_ok()
                    && read_mark(cursor, Punctuation('{')).is_ok()
                {
                    edge_alternatives.push(self.read_edge_block(cursor)?);
                } else {
                    *cursor = alt_saved;
                    break;
                }
            }
        }
        if self.consume_keyword(cursor, words::WITHIN).is_ok() {
            self.consume_keyword(cursor, words::NEAREST)?;
            edges.push(PatternEdge {
                axis: PatternAxis::Nearest,
                through: PatternPath::Direct,
                seal: Quantifier::Exists,
                key: EdgeKeySpec::Unkeyed,
                target: self.read_tree(cursor)?,
            });
        }
        let mut tree = WrittenPattern {
            bind,
            head,
            class,
            spatial,
            edges,
            edge_alternatives,
            properties: Vec::new(),
        };
        if self.consume_keyword(cursor, words::WHERE).is_ok() {
            self.read_where_clause(cursor, &mut tree, conditions, or_groups, inline_facts)?;
        }
        Ok(tree)
    }

    /// Read one or more names separated by `sep`.
    fn read_names(
        &self,
        cursor: &mut QueryCursor<'_>,
        sep: Punctuation,
    ) -> Result<Vec<WordText>, ByteOffset> {
        let mut items = vec![self.read_name(cursor)?];
        while read_mark(cursor, sep).is_ok() {
            items.push(self.read_name(cursor)?);
        }
        Ok(items)
    }

    /// Read a correlated scope, including its reduction and optional wrapper path.
    fn read_edge(&self, cursor: &mut QueryCursor<'_>) -> Result<PatternEdge, ByteOffset> {
        let count = self.consume_keyword(cursor, words::COUNT);
        let mut seal = if count.is_ok() {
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
        let mut field_contains = false;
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
                    field_contains = true;
                }
                PatternAxis::Field(field)
            }
        };
        let through = if self.consume_keyword(cursor, words::THROUGH).is_ok() {
            read_mark(cursor, Punctuation('('))?;
            let step = self.read_name(cursor)?;
            read_mark(cursor, Punctuation(')'))?;
            read_mark(cursor, Punctuation('*'))?;
            PatternPath::Through(step)
        } else if self.consume_keyword(cursor, words::OUTSIDE).is_ok() {
            read_mark(cursor, Punctuation('('))?;
            let stops = self.read_names(cursor, Punctuation('|'))?;
            read_mark(cursor, Punctuation(')'))?;
            PatternPath::Outside(stops)
        } else {
            PatternPath::Direct
        };
        let target = self.read_tree(cursor)?;
        let key = if matches!(axis, PatternAxis::After | PatternAxis::Before)
            && self.consume_keyword(cursor, words::BY).is_ok()
        {
            EdgeKeySpec::By(self.read_name(cursor)?)
        } else {
            EdgeKeySpec::Unkeyed
        };
        if count.is_ok() {
            read_mark(cursor, Punctuation(')'))?;
            seal = if read_mark(cursor, Punctuation('>')).is_ok() {
                Quantifier::MoreThan(self.read_number(cursor)?)
            } else {
                read_mark(cursor, Punctuation('='))?;
                Quantifier::Count(self.read_number(cursor)?)
            };
        }
        if field_contains {
            let wrapped = WrittenPattern {
                bind: CaptureName::Anonymous,
                head: PatternHead::Kinds(vec![WordText::from(words::WILDCARD.0.to_owned())]),
                class: ElementClass::Node,
                spatial: WrittenSpatialFilter::Any,
                properties: Vec::new(),
                edges: vec![PatternEdge {
                    axis: PatternAxis::Contains,
                    through,
                    seal: Quantifier::Exists,
                    key: EdgeKeySpec::Unkeyed,
                    target,
                }],
                edge_alternatives: Vec::new(),
            };
            return Ok(PatternEdge { axis, through: PatternPath::Direct, seal, key, target: wrapped });
        }
        Ok(PatternEdge { axis, through, seal, key, target })
    }

    /// Read one branch of a `step` declaration (`[bind:] Kind.(field | _) [where bind.prop ...]`).
    fn read_step_branch(&self, cursor: &mut QueryCursor<'_>) -> Result<WrapperStep, ByteOffset> {
        let saved = *cursor;
        let bind = if let Ok(name) = self.read_name(cursor)
            && read_mark(cursor, Punctuation(':')).is_ok()
        {
            CaptureName::Named(name)
        } else {
            *cursor = saved;
            CaptureName::Anonymous
        };
        let kind = self.read_name(cursor)?;
        read_mark(cursor, Punctuation('.'))?;
        let field = if self.consume_keyword(cursor, words::WILDCARD).is_ok() {
            WrittenWrapperField::Any
        } else {
            WrittenWrapperField::Named(self.read_name(cursor)?)
        };
        let mut properties = Vec::new();
        if self.consume_keyword(cursor, words::WHERE).is_ok() {
            let CaptureName::Named(expected) = bind else {
                return Err(cursor.position);
            };
            loop {
                if self.read_name(cursor)? != expected {
                    return Err(cursor.position);
                }
                read_mark(cursor, Punctuation('.'))?;
                properties.push(
                    ParsedProperty::try_from((&mut *cursor, &self.tokens, InlineFactMode::Allowed))?
                        .0,
                );
                if self.consume_keyword(cursor, words::AND).is_err() {
                    break;
                }
            }
        }
        Ok(WrapperStep { kind, field, properties })
    }

    /// Read definitions and one or more terminal projections.
    fn read_rule<'a>(&'a self, cursor: &mut QueryCursor<'a>) -> Result<MatchRule, PatternError> {
        let mut patterns = Vec::new();
        let mut steps = Vec::new();
        let mut consts = Vec::new();
        loop {
            let import = self.consume_keyword(cursor, words::IMPORT);
            let decl_kind = if self.consume_keyword(cursor, words::PATTERN).is_ok() {
                DeclarationKind::Pattern
            } else if self.consume_keyword(cursor, words::STEP).is_ok() {
                DeclarationKind::Step
            } else if self.consume_keyword(cursor, words::CONST).is_ok() {
                DeclarationKind::Const
            } else if import.is_ok() {
                return Err(cursor.position.into());
            } else {
                break;
            };
            let declared = self.read_name(cursor)?;
            let mut declaration = |body: &mut QueryCursor<'_>, name| -> Result<(), ByteOffset> {
                read_mark(body, Punctuation('='))?;
                match decl_kind {
                    DeclarationKind::Pattern => {
                        let first = self.read_tree(body)?;
                        let mut alternatives = Vec::new();
                        while read_mark(body, Punctuation('|')).is_ok() {
                            alternatives.push(self.read_tree(body)?);
                        }
                        patterns.push(PatternDefinition {
                            name,
                            body: first,
                            alternatives,
                        });
                    }
                    DeclarationKind::Step => {
                        let first = self.read_step_branch(body)?;
                        let mut alternatives = Vec::new();
                        while read_mark(body, Punctuation('|')).is_ok() {
                            alternatives.push(self.read_step_branch(body)?);
                        }
                        steps.push(StepDefinition {
                            name,
                            first_branch: first,
                            alternatives,
                        });
                    }
                    DeclarationKind::Const => {
                        let ParsedConstValue(value) =
                            ParsedConstValue::try_from((body, &self.tokens))?;
                        consts.push(ConstDefinition { name, value });
                    }
                }
                Ok(())
            };
            if import.is_ok() {
                self.consume_keyword(cursor, words::FROM)?;
                let module = self.read_name(cursor)?;
                let source = self.library.0.get(&module).ok_or(cursor.position)?;
                let mut external = QueryCursor::from(source.as_ref());
                let read_import = || -> Result<(), ByteOffset> {
                    self.consume_keyword(&mut external, Terminal::from(decl_kind))?;
                    drop(TrimmedSpace::from(&mut external));
                    let start = external.position;
                    if self.read_name(&mut external)? != declared {
                        return Err(start);
                    }
                    declaration(&mut external, declared)?;
                    read_mark(&mut external, Punctuation(';'))?;
                    let ConsumedEnd = ConsumedEnd::try_from(&mut external)?;
                    Ok(())
                };
                read_import().map_err(|offset| PatternError::Module(module, offset))?;
            } else {
                declaration(cursor, declared)?;
            }
            read_mark(cursor, Punctuation(';'))?;
        }
        let first = self.read_clause(cursor)?;
        let mut alternatives = Vec::new();
        while !<&str>::from(read_space(cursor)).is_empty() {
            alternatives.push(self.read_clause(cursor)?);
        }
        Ok(MatchRule { patterns, steps, consts, first, alternatives })
    }

    /// Every match has its own bindings, predicates and projection.
    fn read_clause(&self, cursor: &mut QueryCursor<'_>) -> Result<WrittenClause, PatternError> {
        self.consume_keyword(cursor, words::MATCH)?;
        let (mut conditions, mut or_groups) = (Vec::new(), Vec::new());
        let root = self.read_shape(cursor, &mut conditions, &mut or_groups, InlineFactMode::ClauseOnly)?;
        read_mark(cursor, Punctuation(';'))?;
        let output = if self.consume_keyword(cursor, words::EXCLUDE).is_ok() {
            ClauseOutput::Exclude
        } else {
            self.consume_keyword(cursor, words::EMIT)?;
            ClauseOutput::Emit
        };
        let ParsedProjection { emit, extent: proj } = ParsedProjection::try_from((&mut *cursor, &self.tokens))?;
        let BuiltClauseExtent(extent) = BuiltClauseExtent::try_from((output, proj, cursor.position))?;
        let ParsedSuppression(suppression) = ParsedSuppression::try_from((&mut *cursor, &self.tokens, &self.library))?;
        read_mark(cursor, Punctuation(';'))?;
        Ok(WrittenClause { root, emit, extent, conditions, or_groups, suppression })
    }
}
