//! Pure typed builders for node properties, clause extents, path quantifiers, and comment specs.

use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{
    AffixKind, ClauseOutput, FactPolicy, ParsedCommentSpec, Polarity, PolicyDecision, PropertyClass,
};
use crate::pattern::types::{
    CaptureName, InlineFactValue, NodeProperty, OccurrenceTest, WitnessSelection, WordSet,
    WrittenExtent,
};
use crate::query_tokens::types::{ByteOffset, WordText};
use ryo_relations::cells::types::Integer;

/// Build a typed set-membership node property from `in` / `not in`.
pub(super) fn build_set_property(
    name: WordText,
    polarity: Polarity,
    values: WordSet,
    fact_policy: FactPolicy,
    position: ByteOffset,
) -> Result<NodeProperty, ByteOffset> {
    match (name.as_ref(), polarity) {
        (n, Polarity::Negated) if n == words::OP.0 => Ok(NodeProperty::OpNotIn(values)),
        (n, Polarity::Positive) if n == words::OP.0 => Ok(NodeProperty::OpIn(values)),
        (n, Polarity::Negated) if n == words::TEXT.0 || n == words::SOURCE.0 => {
            Ok(NodeProperty::SourceNotIn(values))
        }
        (n, Polarity::Positive) if n == words::TEXT.0 || n == words::SOURCE.0 => {
            Ok(NodeProperty::SourceIn(values))
        }
        _ if fact_policy.inline_facts == PolicyDecision::Permit => Ok(NodeProperty::Fact {
            property: name,
            operator: match polarity {
                Polarity::Negated => [words::NOT.0, words::IN.0].join(words::SPACE).into(),
                Polarity::Positive => words::IN.0.to_owned().into(),
            },
            value: InlineFactValue::ByteSet(values),
        }),
        _ => Err(position),
    }
}

/// Build a typed lexical affix node property from `starts_with` / `ends_with`.
pub(super) fn build_affix_property(
    name: &WordText,
    kind: AffixKind,
    polarity: Polarity,
    value: WordText,
    position: ByteOffset,
) -> Result<NodeProperty, ByteOffset> {
    if name.as_ref() != words::TEXT.0 && name.as_ref() != words::SOURCE.0 {
        return Err(position);
    }
    Ok(match (kind, polarity) {
        (AffixKind::Prefix, Polarity::Positive) => NodeProperty::StartsWith(value),
        (AffixKind::Prefix, Polarity::Negated) => NodeProperty::NotStartsWith(value),
        (AffixKind::Suffix, Polarity::Positive) => NodeProperty::EndsWith(value),
        (AffixKind::Suffix, Polarity::Negated) => NodeProperty::NotEndsWith(value),
    })
}

/// Validate and build a clause extent for `emit` vs `exclude`.
pub(super) fn build_clause_extent(
    output: ClauseOutput,
    projection: WrittenExtent,
    position: ByteOffset,
) -> Result<WrittenExtent, ByteOffset> {
    match (output, projection) {
        (ClauseOutput::Exclude, WrittenExtent::Single) => {
            Ok(WrittenExtent::Exclude(CaptureName::Anonymous))
        }
        (ClauseOutput::Exclude, WrittenExtent::Keyed(key)) => {
            Ok(WrittenExtent::Exclude(CaptureName::Named(key)))
        }
        (ClauseOutput::Exclude, WrittenExtent::Span(end)) => Ok(WrittenExtent::ExcludeSpan(end)),
        (ClauseOutput::Exclude, _) => Err(position),
        (ClauseOutput::Emit, extent) => Ok(extent),
    }
}

/// Build a typed node property from an inline `(name, op, value)` predicate.
pub(super) fn build_inline_property(
    name: WordText,
    op: Terminal,
    value: WordText,
    fact_policy: FactPolicy,
    position: ByteOffset,
) -> Result<NodeProperty, ByteOffset> {
    let is_eq = op.0 == words::INLINE_EQ.0;
    let is_ne = op.0 == words::INLINE_NE.0;
    let is_matches = op.0 == words::MATCHES.0;
    let is_excludes = op.0 == words::EXCLUDES.0;
    let is_text = name.as_ref() == words::TEXT.0 || name.as_ref() == words::SOURCE.0;
    if (name.as_ref() == words::MATCHES.0 && is_eq) || (is_text && is_matches) {
        Ok(NodeProperty::Matches(value))
    } else if (name.as_ref() == words::EXCLUDES.0 && is_eq) || (is_text && is_excludes) {
        Ok(NodeProperty::Excludes(value))
    } else if name.as_ref() == words::CAPTURE.0 && is_eq {
        Ok(NodeProperty::Capture(value))
    } else if name.as_ref() == words::SOURCE.0 && is_eq {
        Ok(NodeProperty::Source(value))
    } else if name.as_ref() == words::TEXT.0 && is_eq {
        Ok(NodeProperty::Text(value))
    } else if is_text && is_ne {
        Ok(NodeProperty::SourceNotIn(WordSet::Literal(vec![value])))
    } else if name.as_ref() == words::OP.0 && is_eq {
        Ok(NodeProperty::Op(value))
    } else if name.as_ref() == words::OP.0 && is_ne {
        Ok(NodeProperty::OpNotIn(WordSet::Literal(vec![value])))
    } else if fact_policy.inline_facts != PolicyDecision::Permit
        || PropertyClass::from(name.as_ref()) == PropertyClass::Reserved
    {
        Err(position)
    } else {
        Ok(NodeProperty::Fact {
            property: name,
            operator: op.0.to_owned().into(),
            value: InlineFactValue::Bytes(value),
        })
    }
}

/// Build a typed node property from an inline `(property, op, $param)` restriction.
pub(super) fn build_param_property(
    property: WordText,
    op: Terminal,
    param: WordText,
    fact_policy: FactPolicy,
    position: ByteOffset,
) -> Result<NodeProperty, ByteOffset> {
    let reserved_op = op.0 == words::INLINE_EQ.0
        || op.0 == words::INLINE_NE.0
        || op.0 == words::MATCHES.0
        || op.0 == words::EXCLUDES.0;
    let inline_ok = fact_policy.inline_facts == PolicyDecision::Permit
        || (PropertyClass::from(property.as_ref()) == PropertyClass::Reserved && reserved_op)
        || (property.as_ref() == words::LINE.0 && op.0 == words::INLINE_EQ.0);
    if !inline_ok {
        return Err(position);
    }
    Ok(NodeProperty::Param {
        property,
        operator: op.0.to_owned().into(),
        param,
    })
}

/// Build a typed path occurrence quantifier from its keyword spelling.
pub(super) fn build_occurrence_test(
    mode: &WordText,
    position: ByteOffset,
) -> Result<OccurrenceTest, ByteOffset> {
    let text = mode.as_ref();
    if text == words::MISSING.0 {
        Ok(OccurrenceTest::Missing)
    } else if text == words::REPEATED.0 {
        Ok(OccurrenceTest::Repeated)
    } else if text == words::PRESENT.0 {
        Ok(OccurrenceTest::Present)
    } else if text == words::ABSENT.0 {
        Ok(OccurrenceTest::Absent)
    } else {
        Err(position)
    }
}

/// Build a one-argument projection extent (`first(x)` or `line(x)`).
pub(super) fn build_unary_extent(
    mode: &WordText,
    position: ByteOffset,
) -> Result<WrittenExtent, ByteOffset> {
    let text = mode.as_ref();
    if text == words::FIRST.0 {
        Ok(WrittenExtent::First)
    } else if text == words::LINE_CLASS.0 {
        Ok(WrittenExtent::Line)
    } else {
        Err(position)
    }
}

/// Build a two-argument projection extent from its mode keyword and end binding.
pub(super) fn build_extent(
    mode: &WordText,
    end: WordText,
    position: ByteOffset,
) -> Result<WrittenExtent, ByteOffset> {
    let text = mode.as_ref();
    if text == words::SPAN.0 {
        Ok(WrittenExtent::Span(end))
    } else if text == words::THROUGH_LINE.0 {
        Ok(WrittenExtent::ThroughLine(end))
    } else if text == words::UNTIL.0 {
        Ok(WrittenExtent::Until(end))
    } else if text == words::SINCE.0 {
        Ok(WrittenExtent::Since(end))
    } else if text == words::LINE_UNTIL.0 {
        Ok(WrittenExtent::LineUntil(end))
    } else if text == words::GAP.0 {
        Ok(WrittenExtent::Gap(end))
    } else if text == words::KEYED.0 {
        Ok(WrittenExtent::Keyed(end))
    } else {
        Err(position)
    }
}

/// Form an operator spelling from a keyword and polarity.
pub(super) fn build_operator(keyword: Terminal, polarity: Polarity) -> WordText {
    match polarity {
        Polarity::Negated => [words::NOT.0, keyword.0].join(words::SPACE).into(),
        Polarity::Positive => keyword.0.to_owned().into(),
    }
}

/// Build a 1-based witness selector ordinal (`#1`, `#2`, ...).
pub(super) fn build_witness_selection(
    value: Integer,
    position: ByteOffset,
) -> Result<WitnessSelection, ByteOffset> {
    let Ok(ordinal) = usize::try_from(i64::from(value)) else {
        return Err(position);
    };
    let index = ordinal.checked_sub(1).ok_or(position)?;
    Ok(WitnessSelection::At(index.into()))
}

/// Build an inline comment suppression policy from its 3 arguments.
pub(super) fn build_inline_comments(
    args: Vec<WordText>,
    position: ByteOffset,
) -> Result<ParsedCommentSpec, ByteOffset> {
    let fixed: Result<[WordText; 3], Vec<WordText>> = args.try_into();
    let [rule, directive, entry] = match fixed {
        Ok(items) => items,
        Err(err) => {
            drop(err);
            return Err(position);
        }
    };
    Ok(ParsedCommentSpec {
        rules: Box::new([rule]),
        directive,
        entry,
    })
}
