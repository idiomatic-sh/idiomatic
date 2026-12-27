//! Stateful cursor parser helpers for structural RyoQL declarations, kinds, paths, and `where` clauses.

use crate::pattern::concepts::compare::schema::ParsedOrGroup;
use crate::pattern::concepts::expressions::schema::{ParsedComparison, ParsedProperty};
use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{
    AllowInlineFacts, BranchBoundary, CaptureSeen, ConsumedMark, InlineFactPolicy, PolicyDecision,
    Punctuation, TrimmedSpace,
};
use crate::pattern::types::{
    CaptureName, ConstDefinition, NodeProperty, ParamDefinition, PatternDefinition, PatternPath,
    StepDefinition, WrapperStep, WrittenComparison, WrittenOrBranches, WrittenPattern,
    WrittenSpatialFilter, WrittenWrapperField,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, QueryView, WordText};
use ryo_relations::cells::types::Integer;

/// Accumulated top-level `param`, `pattern`, `step`, and `const` declarations.
pub(super) struct ParsedDeclarations {
    /// Declared static query parameters.
    pub(super) params: Vec<ParamDefinition>,
    /// Lexically scoped pattern definitions.
    pub(super) patterns: Vec<PatternDefinition>,
    /// Lexically scoped wrapper steps.
    pub(super) steps: Vec<StepDefinition>,
    /// Lexically scoped constant string-set or tuple-table aliases.
    pub(super) consts: Vec<ConstDefinition>,
}

impl ParsedDeclarations {
    /// Create empty declaration buffers.
    pub(super) const fn empty() -> Self {
        Self {
            params: Vec::new(),
            patterns: Vec::new(),
            steps: Vec::new(),
            consts: Vec::new(),
        }
    }
}

/// Co-mutated pattern and clause-level `where` accumulators populated while parsing one `where` block.
pub(super) struct WhereAccumulator<'a> {
    /// Target pattern receiving inline node properties.
    pub(super) tree: &'a mut WrittenPattern,
    /// Clause-level `where` conjunctions.
    pub(super) conditions: &'a mut Vec<WrittenComparison>,
    /// Clause-level parenthesized `where (... or ...)` groups.
    pub(super) or_groups: &'a mut Vec<WrittenOrBranches>,
}

/// Stateful cursor bound to the RyoQL token reader.
pub(super) struct ParseCursor<'a, 'i, T> {
    /// Active byte cursor over the query text.
    pub(super) cursor: QueryCursor<'i>,
    /// Shared lexical token reader.
    pub(super) tokens: &'a T,
}

impl<'a, 'i, T> ParseCursor<'a, 'i, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Bind a fresh cursor over `source`.
    pub(super) fn new(source: &'i str, tokens: &'a T) -> Self {
        Self {
            cursor: QueryCursor::from(source),
            tokens,
        }
    }

    /// Current byte offset of the cursor.
    pub(super) const fn offset(&self) -> ByteOffset {
        self.cursor.position
    }

    /// Advance past leading whitespace and return the remaining query view.
    pub(super) fn space(&mut self) -> QueryView<'i> {
        TrimmedSpace::from(&mut self.cursor).0
    }

    /// Advance past leading whitespace without returning the remaining view.
    pub(super) fn skip_space(&mut self) {
        let remaining = TrimmedSpace::from(&mut self.cursor).0;
        debug_assert!(
            <&str>::from(remaining).len() <= <&str>::from(self.cursor.original).len(),
            "trimmed slice remains within original query"
        );
    }

    /// Consume a single required punctuation character or fail at the current offset.
    pub(super) fn mark(&mut self, mark: Punctuation) -> Result<(), ByteOffset> {
        ConsumedMark::try_from((&mut self.cursor, mark)).map(|ConsumedMark| ())
    }

    /// Match a whole reserved word without consuming an identifier prefix.
    pub(super) fn keyword(&mut self, expected: Terminal) -> Result<(), ByteOffset> {
        drop(TrimmedSpace::from(&mut self.cursor));
        let mut probe = self.cursor;
        let Ok(word) = self.tokens.word(&mut probe) else {
            return Err(self.cursor.position);
        };
        if word.0 != expected.0 {
            return Err(self.cursor.position);
        }
        self.cursor = probe;
        Ok(())
    }

    /// Retain a written identifier or quoted name.
    pub(super) fn name(&mut self) -> Result<WordText, ByteOffset> {
        drop(TrimmedSpace::from(&mut self.cursor));
        match self.tokens.name_or_string(&mut self.cursor) {
            Ok(word) => Ok(WordText(word.0.into())),
            Err(..) => Err(self.cursor.position),
        }
    }

    /// Bound nonnegative count or line.
    pub(super) fn number(&mut self) -> Result<Integer, ByteOffset> {
        drop(TrimmedSpace::from(&mut self.cursor));
        match self.tokens.number(&mut self.cursor) {
            Ok(value) => Ok(value),
            Err(..) => Err(self.cursor.position),
        }
    }

    /// Read one or more names separated by `sep`.
    pub(super) fn names(&mut self, sep: Punctuation) -> Result<Vec<WordText>, ByteOffset> {
        let mut items = vec![self.name()?];
        while self.mark(sep).is_ok() {
            items.push(self.name()?);
        }
        Ok(items)
    }

    /// Peek past `|` to decide whether it begins a new disjunctive pattern branch or another kind.
    fn classify_bar_boundary(&self) -> BranchBoundary {
        let mut probe = ParseCursor {
            cursor: self.cursor,
            tokens: self.tokens,
        };
        let rest = <&str>::from(probe.space());
        if rest.starts_with(['@', '{']) {
            return BranchBoundary::NewBranch;
        }
        if probe.keyword(words::NODE).is_ok()
            || probe.keyword(words::EXCEPT).is_ok()
            || probe.keyword(words::TOKEN).is_ok()
            || probe.keyword(words::ELEMENT).is_ok()
            || probe.keyword(words::FILE).is_ok()
            || probe.keyword(words::LINE_CLASS).is_ok()
        {
            return BranchBoundary::NewBranch;
        }
        let mut bind_probe = ParseCursor {
            cursor: self.cursor,
            tokens: self.tokens,
        };
        if bind_probe.name().is_ok() && bind_probe.mark(Punctuation(':')).is_ok() {
            return BranchBoundary::NewBranch;
        }
        BranchBoundary::KindAlternative
    }

    /// Read one or more kind names separated by `|`, stopping before a new disjunctive branch.
    pub(super) fn kind_list(&mut self) -> Result<Vec<WordText>, ByteOffset> {
        let mut items = vec![self.name()?];
        loop {
            let saved = self.cursor;
            if self.mark(Punctuation('|')).is_err() {
                break;
            }
            if self.classify_bar_boundary() == BranchBoundary::NewBranch {
                self.cursor = saved;
                break;
            }
            items.push(self.name()?);
        }
        Ok(items)
    }

    /// Read optional `outside(k1, ...)` or `inside(k1, ...)` spatial containment filter.
    pub(super) fn spatial_filter(&mut self) -> Result<WrittenSpatialFilter, ByteOffset> {
        if self.keyword(words::OUTSIDE).is_ok() {
            self.mark(Punctuation('('))?;
            let kinds = self.names(Punctuation(','))?;
            self.mark(Punctuation(')'))?;
            Ok(WrittenSpatialFilter::Outside(kinds))
        } else if self.keyword(words::INSIDE).is_ok() {
            self.mark(Punctuation('('))?;
            let kinds = self.names(Punctuation(','))?;
            self.mark(Punctuation(')'))?;
            Ok(WrittenSpatialFilter::Inside(kinds))
        } else {
            Ok(WrittenSpatialFilter::Any)
        }
    }

    /// Read the optional `through(step)*` or `outside(k1 | ...)` edge path modifier.
    pub(super) fn edge_path(&mut self) -> Result<PatternPath, ByteOffset> {
        if self.keyword(words::THROUGH).is_ok() {
            self.mark(Punctuation('('))?;
            let step = self.name()?;
            self.mark(Punctuation(')'))?;
            self.mark(Punctuation('*'))?;
            Ok(PatternPath::Through(step))
        } else if self.keyword(words::OUTSIDE).is_ok() {
            self.mark(Punctuation('('))?;
            let stops = self.names(Punctuation('|'))?;
            self.mark(Punctuation(')'))?;
            Ok(PatternPath::Outside(stops))
        } else {
            Ok(PatternPath::Direct)
        }
    }

    /// Read one branch of a `step` declaration (`[bind:] Kind.(field | _) [where bind.prop ...]`).
    pub(super) fn step_branch(&mut self) -> Result<WrapperStep, ByteOffset> {
        let saved = self.cursor;
        let bind = if let Ok(name) = self.name()
            && self.mark(Punctuation(':')).is_ok()
        {
            CaptureName::Named(name)
        } else {
            self.cursor = saved;
            CaptureName::Anonymous
        };
        let kind = self.name()?;
        self.mark(Punctuation('.'))?;
        let field = if self.keyword(words::WILDCARD).is_ok() {
            WrittenWrapperField::Any
        } else {
            WrittenWrapperField::Named(self.name()?)
        };
        let mut properties = Vec::new();
        if self.keyword(words::WHERE).is_ok() {
            let CaptureName::Named(expected) = bind else {
                return Err(self.cursor.position);
            };
            properties.reserve(2);
            loop {
                if self.name()? != expected {
                    return Err(self.cursor.position);
                }
                self.mark(Punctuation('.'))?;
                properties.push(
                    ParsedProperty::try_from((&mut self.cursor, self.tokens, AllowInlineFacts))?.0,
                );
                if self.keyword(words::AND).is_err() {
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

    /// Read the `where` conjunction list attached to a shape.
    pub(super) fn where_clause<P>(
        &mut self,
        target: &mut WhereAccumulator<'_>,
        policy: P,
    ) -> Result<(), ByteOffset>
    where
        P: InlineFactPolicy,
    {
        let mut capture_seen = CaptureSeen::from_properties(&target.tree.properties);
        loop {
            let post_capture = P::STOP_AFTER_CAPTURE == PolicyDecision::Permit
                && capture_seen == CaptureSeen::Present;
            let mut local = ParseCursor {
                cursor: self.cursor,
                tokens: self.tokens,
            };
            if !post_capture
                && let Ok(name) = local.name()
                && CaptureName::Named(name) == target.tree.bind
                && local.mark(Punctuation('.')).is_ok()
                && let Ok(ParsedProperty(property)) =
                    ParsedProperty::try_from((&mut local.cursor, self.tokens, policy))
                && !<&str>::from(local.space()).starts_with(['.', '+', '-', '('])
            {
                self.cursor = local.cursor;
                if matches!(property, NodeProperty::Capture(_)) {
                    capture_seen = CaptureSeen::Present;
                }
                target.tree.properties.push(property);
            } else {
                let mut group_probe = ParseCursor {
                    cursor: self.cursor,
                    tokens: self.tokens,
                };
                if group_probe.mark(Punctuation('(')).is_ok()
                    && let Ok(ParsedOrGroup(branches)) =
                        ParsedOrGroup::try_from((&mut group_probe.cursor, self.tokens))
                {
                    self.cursor = group_probe.cursor;
                    target.or_groups.push(branches);
                } else {
                    target
                        .conditions
                        .push(ParsedComparison::try_from((&mut self.cursor, self.tokens))?.0);
                }
            }
            if self.keyword(words::AND).is_err() {
                break;
            }
        }
        Ok(())
    }
}
