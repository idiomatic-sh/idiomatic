//! Structural grammar classification tables, delimiter cursor operations, and typed node-property builders.
use super::constants::{self as words, Terminal};
use super::types::{
    CaptureName, ElementClass, InlineFactValue, NodeProperty, OccurrenceTest, PatternAxis,
    PatternError, WitnessSelection, WordSet, WrittenExtent,
};
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, QueryView, WordText};
use ryo_relations::cells::types::Integer;

/// Whether inline `where` accepts arbitrary fact predicates (nested shapes only;
/// root `where` lowers those into clause-level `conditions`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InlineFactMode {
    /// Inside a nested shape where clause-level `conditions` are unavailable.
    Allowed,
    /// At the root shape where clause-level `conditions` own general predicates.
    ClauseOnly,
}

/// A single delimiter in the structural grammar.
#[derive(Clone, Copy)]
pub(in crate::pattern) struct Punctuation(pub(in crate::pattern) char);

/// Element class keywords ordered before the default `node` class.
pub(super) const CLASS_KEYWORDS: &[(Terminal, ElementClass)] = &[
    (words::TOKEN, ElementClass::Token),
    (words::ELEMENT, ElementClass::Element),
    (words::FILE, ElementClass::File),
    (words::LINE_CLASS, ElementClass::Line),
];

/// Compound comparison keywords that accept an optional `not` prefix.
pub(super) const COMPOUND_PREDICATES: &[Terminal] =
    &[words::STARTS_WITH, words::ENDS_WITH, words::GLOB];

/// Axis keyword pairs ordered for deterministic keyword probing.
pub(super) const AXIS_KEYWORDS: &[(Terminal, PatternAxis)] = &[
    (words::HAS, PatternAxis::Has),
    (words::CONTAINS_SELF, PatternAxis::ContainsSelf),
    (words::CONTAINS, PatternAxis::Contains),
    (words::AFTER, PatternAxis::After),
    (words::PARENT, PatternAxis::Parent),
    (words::NEAREST, PatternAxis::Nearest),
    (words::ANCESTOR, PatternAxis::Ancestor),
    (words::BEFORE, PatternAxis::Before),
    (words::NEXT, PatternAxis::Next),
    (words::PREV, PatternAxis::Prev),
    (words::PRIOR, PatternAxis::Prior),
    (words::LEADING, PatternAxis::Leading),
    (words::DECLARATION, PatternAxis::Declaration),
    (words::SHADOWED, PatternAxis::Shadowed),
];

/// Trimmed leading source view produced by advancing a cursor past ASCII whitespace.
pub(in crate::pattern) struct TrimmedSpace<'i>(pub(in crate::pattern) QueryView<'i>);

impl<'i> From<&mut QueryCursor<'i>> for TrimmedSpace<'i> {
    fn from(cursor: &mut QueryCursor<'i>) -> Self {
        let text = <&str>::from(cursor.original);
        let rest = text.split_at(usize::from(cursor.position)).1.trim_start();
        cursor.position = (text.len() - rest.len()).into();
        Self(rest.into())
    }
}

/// Proof that only ASCII whitespace remains at the end of a query cursor.
pub(in crate::pattern) struct ConsumedEnd;

impl TryFrom<&mut QueryCursor<'_>> for ConsumedEnd {
    type Error = ByteOffset;

    fn try_from(cursor: &mut QueryCursor<'_>) -> Result<Self, Self::Error> {
        if <&str>::from(TrimmedSpace::from(&mut *cursor).0).is_empty() {
            Ok(Self)
        } else {
            Err(cursor.position)
        }
    }
}

/// Proof that one expected punctuation mark was consumed at the cursor.
pub(in crate::pattern) struct ConsumedMark;

impl TryFrom<(&mut QueryCursor<'_>, Punctuation)> for ConsumedMark {
    type Error = ByteOffset;

    fn try_from((cursor, mark): (&mut QueryCursor<'_>, Punctuation)) -> Result<Self, Self::Error> {
        let rest = <&str>::from(TrimmedSpace::from(&mut *cursor).0);
        if !rest.starts_with(mark.0) {
            return Err(cursor.position);
        }
        cursor.position = (usize::from(cursor.position) + mark.0.len_utf8()).into();
        Ok(Self)
    }
}

/// Longest matching operator token consumed from a fixed terminal table.
pub(super) struct ConsumedOperator(pub(super) &'static str);

impl TryFrom<(&mut QueryCursor<'_>, &'static [Terminal])> for ConsumedOperator {
    type Error = ByteOffset;

    fn try_from(
        (cursor, table): (&mut QueryCursor<'_>, &'static [Terminal]),
    ) -> Result<Self, Self::Error> {
        let rest = <&str>::from(TrimmedSpace::from(&mut *cursor).0);
        let found = table
            .iter()
            .map(|tok| tok.0)
            .find(|tok| rest.starts_with(tok))
            .ok_or(cursor.position)?;
        cursor.position = (usize::from(cursor.position) + found.len()).into();
        Ok(Self(found))
    }
}

/// Classification of whether a property name is reserved or open to provider facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PropertyClass {
    /// Built-in lexical/structural node property (`text`, `source`, `op`, `matches`, `excludes`, `capture`).
    Reserved,
    /// Open provider-supplied fact property.
    Open,
}

/// Polarity of a negated or positive predicate operator.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Polarity {
    /// Positive match (`in`, `starts_with`, `ends_with`).
    Positive,
    /// Negated match (`not in`, `not starts_with`, `not ends_with`).
    Negated,
}

/// Direction of a lexical affix predicate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AffixKind {
    /// Prefix test (`starts_with`).
    Prefix,
    /// Suffix test (`ends_with`).
    Suffix,
}

/// Output clause mode (`emit` vs `exclude`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClauseOutput {
    /// Positive finding emission.
    Emit,
    /// Set-difference exclusion.
    Exclude,
}

impl From<&str> for PropertyClass {
    fn from(name: &str) -> Self {
        if name == words::TEXT.0
            || name == words::SOURCE.0
            || name == words::OP.0
            || name == words::MATCHES.0
            || name == words::EXCLUDES.0
            || name == words::CAPTURE.0
        {
            Self::Reserved
        } else {
            Self::Open
        }
    }
}

/// Classification of whether a `|` starts a new disjunctive branch or another kind alternative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BranchBoundary {
    /// Start a new disjunctive pattern branch.
    NewBranch,
    /// Continue the current kind union (`a | b`).
    KindAlternative,
}

/// Top-level declaration keyword (`pattern`, `step`, or `const`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeclarationKind {
    /// Structural pattern alias.
    Pattern,
    /// Wrapper step alias.
    Step,
    /// Constant string-set alias.
    Const,
}

impl From<DeclarationKind> for Terminal {
    fn from(kind: DeclarationKind) -> Self {
        match kind {
            DeclarationKind::Pattern => words::PATTERN,
            DeclarationKind::Step => words::STEP,
            DeclarationKind::Const => words::CONST,
        }
    }
}

/// Typed set-membership node property built from `in` / `not in`.
pub(super) struct BuiltSetProperty(pub(super) NodeProperty);

impl TryFrom<(WordText, Polarity, WordSet, InlineFactMode, ByteOffset)> for BuiltSetProperty {
    type Error = ByteOffset;

    fn try_from(
        (name, polarity, values, inline_facts, position): (
            WordText,
            Polarity,
            WordSet,
            InlineFactMode,
            ByteOffset,
        ),
    ) -> Result<Self, Self::Error> {
        let prop = match (name.as_ref(), polarity) {
            (n, Polarity::Negated) if n == words::OP.0 => NodeProperty::OpNotIn(values),
            (n, Polarity::Positive) if n == words::OP.0 => NodeProperty::OpIn(values),
            (n, Polarity::Negated) if n == words::TEXT.0 || n == words::SOURCE.0 => {
                NodeProperty::SourceNotIn(values)
            }
            (n, Polarity::Positive) if n == words::TEXT.0 || n == words::SOURCE.0 => {
                NodeProperty::SourceIn(values)
            }
            _ if inline_facts == InlineFactMode::Allowed => NodeProperty::Fact {
                property: name,
                operator: match polarity {
                    Polarity::Negated => [words::NOT.0, words::IN.0].join(words::SPACE).into(),
                    Polarity::Positive => words::IN.0.to_owned().into(),
                },
                value: InlineFactValue::ByteSet(values),
            },
            _ => return Err(position),
        };
        Ok(Self(prop))
    }
}

/// Typed lexical affix node property built from `starts_with` / `ends_with`.
pub(super) struct BuiltAffixProperty(pub(super) NodeProperty);

impl TryFrom<(&str, AffixKind, Polarity, WordText, ByteOffset)> for BuiltAffixProperty {
    type Error = ByteOffset;

    fn try_from(
        (name, kind, polarity, value, position): (
            &str,
            AffixKind,
            Polarity,
            WordText,
            ByteOffset,
        ),
    ) -> Result<Self, Self::Error> {
        if name != words::TEXT.0 && name != words::SOURCE.0 {
            return Err(position);
        }
        let prop = match (kind, polarity) {
            (AffixKind::Prefix, Polarity::Positive) => NodeProperty::StartsWith(value),
            (AffixKind::Prefix, Polarity::Negated) => NodeProperty::NotStartsWith(value),
            (AffixKind::Suffix, Polarity::Positive) => NodeProperty::EndsWith(value),
            (AffixKind::Suffix, Polarity::Negated) => NodeProperty::NotEndsWith(value),
        };
        Ok(Self(prop))
    }
}

/// Typed clause extent validating `emit` vs `exclude` projection combinations.
pub(super) struct BuiltClauseExtent(pub(super) WrittenExtent);

impl TryFrom<(ClauseOutput, WrittenExtent, ByteOffset)> for BuiltClauseExtent {
    type Error = ByteOffset;

    fn try_from(
        (output, projection, position): (ClauseOutput, WrittenExtent, ByteOffset),
    ) -> Result<Self, Self::Error> {
        let extent = match (output, projection) {
            (ClauseOutput::Exclude, WrittenExtent::Single) => {
                WrittenExtent::Exclude(CaptureName::Anonymous)
            }
            (ClauseOutput::Exclude, WrittenExtent::Keyed(key)) => {
                WrittenExtent::Exclude(CaptureName::Named(key))
            }
            (ClauseOutput::Exclude, WrittenExtent::Span(end)) => WrittenExtent::ExcludeSpan(end),
            (ClauseOutput::Exclude, _) => return Err(position),
            (ClauseOutput::Emit, extent) => extent,
        };
        Ok(Self(extent))
    }
}

/// Typed node property built from an inline `(name, op, value)` predicate.
pub(super) struct BuiltInlineProperty(pub(super) NodeProperty);

impl TryFrom<(WordText, &str, WordText, InlineFactMode, ByteOffset)> for BuiltInlineProperty {
    type Error = ByteOffset;

    fn try_from(
        (name, op, value, inline_facts, position): (
            WordText,
            &str,
            WordText,
            InlineFactMode,
            ByteOffset,
        ),
    ) -> Result<Self, Self::Error> {
        let is_eq = op == words::INLINE_EQ.0;
        let is_ne = op == words::INLINE_NE.0;
        let is_matches = op == words::MATCHES.0;
        let is_excludes = op == words::EXCLUDES.0;
        let is_text = name.as_ref() == words::TEXT.0 || name.as_ref() == words::SOURCE.0;
        let prop = if (name.as_ref() == words::MATCHES.0 && is_eq) || (is_text && is_matches) {
            NodeProperty::Matches(value)
        } else if (name.as_ref() == words::EXCLUDES.0 && is_eq) || (is_text && is_excludes) {
            NodeProperty::Excludes(value)
        } else if name.as_ref() == words::CAPTURE.0 && is_eq {
            NodeProperty::Capture(value)
        } else if name.as_ref() == words::SOURCE.0 && is_eq {
            NodeProperty::Source(value)
        } else if name.as_ref() == words::TEXT.0 && is_eq {
            NodeProperty::Text(value)
        } else if is_text && is_ne {
            NodeProperty::SourceNotIn(WordSet::Literal(vec![value]))
        } else if name.as_ref() == words::OP.0 && is_eq {
            NodeProperty::Op(value)
        } else if name.as_ref() == words::OP.0 && is_ne {
            NodeProperty::OpNotIn(WordSet::Literal(vec![value]))
        } else if inline_facts != InlineFactMode::Allowed
            || PropertyClass::from(name.as_ref()) == PropertyClass::Reserved
        {
            return Err(position);
        } else {
            NodeProperty::Fact {
                property: name,
                operator: op.to_owned().into(),
                value: InlineFactValue::Bytes(value),
            }
        };
        Ok(Self(prop))
    }
}

/// Typed path occurrence quantifier built from its keyword spelling.
pub(in crate::pattern) struct BuiltOccurrenceTest(pub(in crate::pattern) OccurrenceTest);

impl TryFrom<(&str, ByteOffset)> for BuiltOccurrenceTest {
    type Error = ByteOffset;

    fn try_from((mode, position): (&str, ByteOffset)) -> Result<Self, Self::Error> {
        if mode == words::MISSING.0 {
            Ok(Self(OccurrenceTest::Missing))
        } else if mode == words::REPEATED.0 {
            Ok(Self(OccurrenceTest::Repeated))
        } else if mode == words::PRESENT.0 {
            Ok(Self(OccurrenceTest::Present))
        } else if mode == words::ABSENT.0 {
            Ok(Self(OccurrenceTest::Absent))
        } else {
            Err(position)
        }
    }
}

/// Typed one-argument projection extent (`first(x)` or `line(x)`).
pub(in crate::pattern) struct BuiltUnaryExtent(pub(in crate::pattern) WrittenExtent);

impl TryFrom<(&str, ByteOffset)> for BuiltUnaryExtent {
    type Error = ByteOffset;

    fn try_from((mode, position): (&str, ByteOffset)) -> Result<Self, Self::Error> {
        if mode == words::FIRST.0 {
            Ok(Self(WrittenExtent::First))
        } else if mode == words::LINE_CLASS.0 {
            Ok(Self(WrittenExtent::Line))
        } else {
            Err(position)
        }
    }
}

/// Typed two-argument projection extent built from its mode keyword and end binding.
pub(in crate::pattern) struct BuiltExtent(pub(in crate::pattern) WrittenExtent);

impl TryFrom<(&str, WordText, ByteOffset)> for BuiltExtent {
    type Error = ByteOffset;

    fn try_from((mode, end, position): (&str, WordText, ByteOffset)) -> Result<Self, Self::Error> {
        let extent = if mode == words::SPAN.0 {
            WrittenExtent::Span(end)
        } else if mode == words::THROUGH_LINE.0 {
            WrittenExtent::ThroughLine(end)
        } else if mode == words::UNTIL.0 {
            WrittenExtent::Until(end)
        } else if mode == words::SINCE.0 {
            WrittenExtent::Since(end)
        } else if mode == words::LINE_UNTIL.0 {
            WrittenExtent::LineUntil(end)
        } else if mode == words::GAP.0 {
            WrittenExtent::Gap(end)
        } else if mode == words::KEYED.0 {
            WrittenExtent::Keyed(end)
        } else {
            return Err(position);
        };
        Ok(Self(extent))
    }
}

/// Typed operator spelling formed from a keyword and polarity.
pub(super) struct BuiltOperator(pub(super) WordText);

impl From<(Terminal, Polarity)> for BuiltOperator {
    fn from((keyword, polarity): (Terminal, Polarity)) -> Self {
        match polarity {
            Polarity::Negated => Self([words::NOT.0, keyword.0].join(words::SPACE).into()),
            Polarity::Positive => Self(keyword.0.to_owned().into()),
        }
    }
}

/// Typed 1-based witness selector ordinal (`#1`, `#2`, ...).
pub(in crate::pattern) struct BuiltWitnessSelection(pub(in crate::pattern) WitnessSelection);

impl TryFrom<(Integer, ByteOffset)> for BuiltWitnessSelection {
    type Error = ByteOffset;

    fn try_from((value, position): (Integer, ByteOffset)) -> Result<Self, Self::Error> {
        let Ok(ordinal) = usize::try_from(i64::from(value)) else {
            return Err(position);
        };
        let index = ordinal.checked_sub(1).ok_or(position)?;
        Ok(Self(WitnessSelection::At(index.into())))
    }
}

/// Parsed comment-directive policy payload (`rules`, `directive`, `entry`).
pub(in crate::pattern) struct ParsedCommentSpec {
    /// Rule identifiers matched by the directive list.
    pub(in crate::pattern) rules: Box<[WordText]>,
    /// Anchored directive regex over the comment body.
    pub(in crate::pattern) directive: WordText,
    /// Per-entry capture regex over the directive list.
    pub(in crate::pattern) entry: WordText,
}

/// Typed inline comment suppression policy built from its 3 arguments.
pub(in crate::pattern) struct BuiltInlineComments(pub(in crate::pattern) ParsedCommentSpec);

impl TryFrom<(Vec<WordText>, ByteOffset)> for BuiltInlineComments {
    type Error = ByteOffset;

    fn try_from((args, position): (Vec<WordText>, ByteOffset)) -> Result<Self, Self::Error> {
        let [rule, directive, entry] = match <[WordText; 3]>::try_from(args) {
            Ok(items) => items,
            Err(err) => {
                drop(err);
                return Err(position);
            }
        };
        Ok(Self(ParsedCommentSpec {
            rules: Box::new([rule]),
            directive,
            entry,
        }))
    }
}

impl From<ByteOffset> for PatternError {
    fn from(offset: ByteOffset) -> Self {
        Self::Rule(offset)
    }
}
