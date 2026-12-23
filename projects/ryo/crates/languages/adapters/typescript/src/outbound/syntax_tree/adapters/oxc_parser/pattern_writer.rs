//! Parse a requested regular expression once and retain its typed answers.
use super::{
    constants as words,
    types::{RegexBody, RegexCarrier, RegexInput},
};
use oxc_allocator::Allocator;
use oxc_regular_expression::ast::{
    Character, CharacterClassContents, CharacterKind, LookAroundAssertionKind as Assertion,
};
use oxc_regular_expression::{
    ConstructorParser, LiteralParser,
    visit::{RegExpAstKind, Visit},
};
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, SyntaxItem, SyntaxItemKey as Key, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    PatternClass, PatternReference, PatternSequence, PatternStatus,
};
use ryo_language::{ByteSpan, SyntaxProperty as Property, connection::errors::WalkError};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory as _};
/// Borrowed source text.
type Spelling = str;
/// Regex nodes in source order.
pub(super) struct PatternEventReader<'a, T>(&'a mut Vec<T>);
impl<'a, T> From<&'a mut Vec<T>> for PatternEventReader<'a, T> {
    fn from(nodes: &'a mut Vec<T>) -> Self {
        Self(nodes)
    }
}
/// Pattern events bound at construction.
pub(super) trait PatternTraversal {
    /// The parser lends the captured nodes to this visitor.
    type Reader<'a, 'ast: 'a>: From<&'a mut Vec<RegExpAstKind<'ast>>> + Visit<'ast>;
}
/// Direction of character consumption.
#[derive(PartialEq, Eq)]
enum Direction {
    /// Lookahead.
    Forward,
    /// Lookbehind.
    Reverse,
}
impl<'a> Visit<'a> for PatternEventReader<'_, RegExpAstKind<'a>> {
    fn enter_node(&mut self, kind: RegExpAstKind<'a>) {
        self.0.push(kind);
    }
}

/// Map parser locations to the owning occurrence. Indirect values belong to
/// the use site when their initializer lies outside the capture.
fn item(owner: Span, span: Span, key: Key) -> SyntaxItem {
    let relative = if owner.contains_inclusive(span) {
        Span::new(span.start - owner.start, span.end - owner.start)
    } else {
        Span::new(0, owner.size())
    };
    SyntaxItem {
        span: ByteSpan {
            start: relative.start.into(),
            end: relative.end.into(),
        },
        key,
    }
}

/// Determine the alternative, assertion boundary and matching direction.
fn relation(nodes: &[RegExpAstKind<'_>], group: Span, reference: Span) -> PatternReference {
    if group.contains_inclusive(reference) {
        return PatternReference::Nested;
    }
    let mut direction = Direction::Forward;
    for node in nodes {
        if let RegExpAstKind::Disjunction(disjunction) = node
            && disjunction.body.len() > 1
            && disjunction.span.contains_inclusive(reference)
            && disjunction.span.contains_inclusive(group)
            && !disjunction.body.iter().any(|alt| {
                alt.span.contains_inclusive(group) && alt.span.contains_inclusive(reference)
            })
        {
            return PatternReference::Disjunctive;
        }
        if let RegExpAstKind::LookAroundAssertion(assertion) = node
            && assertion.span.contains_inclusive(group)
        {
            if assertion.span.contains_inclusive(reference) {
                direction = if matches!(
                    assertion.kind,
                    Assertion::Lookbehind | Assertion::NegativeLookbehind
                ) {
                    Direction::Reverse
                } else {
                    Direction::Forward
                };
            }
            if !assertion.span.contains_inclusive(reference)
                && matches!(
                    assertion.kind,
                    Assertion::NegativeLookbehind | Assertion::NegativeLookahead
                )
            {
                return PatternReference::Negated;
            }
        }
    }
    if direction == Direction::Reverse && group.end <= reference.start {
        PatternReference::Backward
    } else if direction == Direction::Forward && reference.end <= group.start {
        PatternReference::Forward
    } else {
        PatternReference::Preceding
    }
}

/// Character sequences are contiguous class members. Ranges, escapes
/// representing sets and nested classes interrupt adjacency.
fn sequences(body: &[CharacterClassContents<'_>], owner: Span, out: &mut Vec<SyntaxItem>) {
    let mark = |ch: &Character| {
        char::from_u32(ch.value).is_some_and(|character| {
            character.general_category_group() == GeneralCategoryGroup::Mark
        })
    };
    for (index, pair) in body.windows(2).enumerate() {
        let [
            CharacterClassContents::Character(left),
            CharacterClassContents::Character(next),
        ] = pair
        else {
            continue;
        };
        if left.value == 0x200d
            && let Some(CharacterClassContents::Character(prefix)) =
                index.checked_sub(1).and_then(|prior| body.get(prior))
        {
            out.push(item(
                owner,
                Span::new(prefix.span.start, next.span.end),
                Key::PatternSequence(PatternSequence::JoinedCluster),
            ));
        }
        let category = match (left.value, next.value) {
            (0xd800..=0xdbff, 0xdc00..=0xdfff) => PatternSequence::SurrogatePair,
            (0x1f1e6..=0x1f1ff, 0x1f1e6..=0x1f1ff) => PatternSequence::RegionalIndicator,
            (_, 0x1f3fb..=0x1f3ff) => PatternSequence::EmojiModifier,
            _ if !mark(left) && mark(next) => PatternSequence::CombiningMark,
            _ => continue,
        };
        out.push(item(
            owner,
            Span::new(left.span.start, next.span.end),
            Key::PatternSequence(category),
        ));
    }
}
/// One parsed carrier with answers for each column.
pub(super) struct RegexFacts(Vec<(Property, Result<SyntaxValue, WalkError>)>);
impl RegexFacts {
    /// Extract a property from the cached result.
    pub(super) fn value(&self, property: Property) -> Result<SyntaxValue, WalkError> {
        self.0
            .iter()
            .find(|pair| pair.0 == property)
            .map(|pair| pair.1.clone())
            .ok_or(WalkError::Library)?
    }
    /// Build capture-relative columns in one parser invocation.
    pub(super) fn parse(
        arena: &Allocator,
        source: &Spelling,
        owner: Span,
        input: &RegexInput<'_>,
    ) -> Self {
        let flag_start = input.options.flags_span_offset;
        let parsed = match input.carrier {
            RegexCarrier::Literal => {
                LiteralParser::new(arena, input.body, Some(input.flags), input.options).parse()
            }
            RegexCarrier::Constructor => {
                ConstructorParser::new(arena, input.body, None, input.options).parse()
            }
            RegexCarrier::WithFlags(raw) => {
                ConstructorParser::new(arena, input.body, Some(raw), input.options).parse()
            }
        };
        let mut leaves = Vec::new();
        let mut issues = Vec::new();
        let status = match &parsed {
            Ok(pattern) => {
                <Self as PatternTraversal>::Reader::from(&mut leaves).visit_pattern(pattern);
                PatternStatus::Valid
            }
            Err(error) => {
                let mut status = PatternStatus::Malformed;
                if let Some(label) = error.labels.as_slice().first() {
                    let start = label.offset();
                    if let RegexCarrier::WithFlags(raw) = input.carrier
                        && {
                            start >= flag_start
                                && usize::try_from(start - flag_start)
                                    .is_ok_and(|offset| offset < raw.len())
                        }
                    {
                        status = PatternStatus::MalformedFlags;
                    }
                    issues.push(item(
                        owner,
                        Span::new(
                            start,
                            if status == PatternStatus::MalformedFlags {
                                start
                            } else {
                                start + label.len()
                            },
                        ),
                        Key::PatternIssue(status),
                    ));
                }
                status
            }
        };
        Self(
            [
                Property::PatternStatus,
                Property::PatternIssue,
                Property::PatternFlags,
                Property::PatternCharacter,
                Property::PatternClass,
                Property::PatternReference,
                Property::PatternSequence,
            ]
            .into_iter()
            .map(|property| {
                let result = project(property, source, owner, input, &leaves, status, &issues)
                    .map_err(|_column| WalkError::Library);
                (property, result)
            })
            .collect(),
        )
    }
}
/// Preserve the parsed character form separately from its original spelling.
fn character_key(character: &Character, source: &Spelling) -> Key {
    let raw = character.span.source_text(source);
    let escape = match character.kind {
        CharacterKind::HexadecimalEscape => CharacterEscape::Hex,
        CharacterKind::UnicodeEscape => CharacterEscape::Unicode,
        CharacterKind::Null => CharacterEscape::Octal(1),
        CharacterKind::Octal1 | CharacterKind::Octal2 | CharacterKind::Octal3 => {
            // Constructor spans include the string escape for the backslash.
            let digits = raw
                .chars()
                .rev()
                .take_while(|digit| digit.is_digit(8))
                .count();
            CharacterEscape::Octal(digits)
        }
        CharacterKind::ControlLetter | CharacterKind::SingleEscape => CharacterEscape::Control,
        CharacterKind::Identifier | CharacterKind::Symbol => {
            if raw.starts_with(words::CHARACTER_HEX_PREFIX) {
                CharacterEscape::Hex
            } else if raw.starts_with(words::CHARACTER_UNICODE_PREFIX) {
                CharacterEscape::Unicode
            } else if raw.starts_with('\\') {
                CharacterEscape::Escaped
            } else {
                CharacterEscape::Literal
            }
        }
    };
    Key::PatternCharacter {
        escape,
        code_point: character.value,
    }
}

/// Select a single column without re-parsing the carrier.
fn project(
    property: Property,
    source: &Spelling,
    owner: Span,
    input: &RegexInput<'_>,
    nodes: &[RegExpAstKind<'_>],
    status: PatternStatus,
    issues: &[SyntaxItem],
) -> Result<SyntaxValue, Property> {
    let mut items = Vec::new();
    let result = match property {
        Property::PatternStatus
            if input.body_kind == RegexBody::Static || status == PatternStatus::MalformedFlags =>
        {
            SyntaxValue::PatternStatus(status)
        }
        Property::PatternFlags => SyntaxValue::Text(input.flags.into()),
        Property::PatternIssue => SyntaxValue::Items(issues.into()),
        Property::PatternReference => references(nodes, owner),
        Property::PatternCharacter => {
            for node in nodes {
                if let RegExpAstKind::Character(character) = node {
                    items.push(item(
                        owner,
                        character.span,
                        character_key(character, source),
                    ));
                }
            }
            SyntaxValue::Items(items.into())
        }
        Property::PatternClass | Property::PatternSequence => {
            for node in nodes {
                let RegExpAstKind::CharacterClass(character) = node else {
                    continue;
                };
                if property == Property::PatternSequence {
                    sequences(&character.body, owner, &mut items);
                    continue;
                }
                let kind = if character.negative {
                    PatternClass::Negated
                } else if character.body.is_empty() {
                    PatternClass::Empty
                } else {
                    PatternClass::Populated
                };
                items.push(item(owner, character.span, Key::PatternClass(kind)));
            }
            SyntaxValue::Items(items.into())
        }
        Property::PatternStatus => SyntaxValue::Absent,
        Property::BindingTarget
        | Property::BindingAccess
        | Property::BindingId
        | Property::BindingKind
        | Property::BindingReads
        | Property::BindingWrites
        | Property::BindingDepth
        | Property::BindingDeclaration
        | Property::BindingValueReads
        | Property::BindingState
        | Property::StringDecoded
        | Property::StringEscaped
        | Property::StringRaw
        | Property::ScopeId
        | Property::FlowPath
        | Property::FlowReachable
        | Property::FlowImplicitReturn
        | Property::ExpressionPure
        | Property::ExpressionKey
        | Property::DecorationArguments
        | Property::DecorationTarget
        | Property::DecorationItem
        | Property::StaticName
        | Property::NumericDigits
        | Property::NumericExact
        | Property::NumericFloat
        | Property::NumericFractionGroup
        | Property::NumericFractionLength
        | Property::NumericIntegerGroup
        | Property::NumericIntegerLength
        | Property::NumericOrder
        | Property::NumericRadix
        | Property::NumericSuffix
        | Property::NumericValue
        | Property::NumericWidth
        | Property::RangeEnd
        | Property::RangeStart => return Err(property),
    };
    Ok(result)
}

/// Record every relation, including references to an already matched capture.
fn references(nodes: &[RegExpAstKind<'_>], owner: Span) -> SyntaxValue {
    let groups = nodes
        .iter()
        .filter_map(|it| {
            if let RegExpAstKind::CapturingGroup(group) = it {
                Some(group)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let mut items = Vec::new();
    for node in nodes {
        let Some(group) = (if let RegExpAstKind::IndexedReference(reference) = node {
            usize::try_from(reference.index)
                .map_or(None, |index| index.checked_sub(1))
                .and_then(|index| groups.get(index))
        } else if let RegExpAstKind::NamedReference(reference) = node {
            groups
                .iter()
                .find(|group| group.name == Some(reference.name))
        } else {
            continue;
        }) else {
            continue;
        };
        {
            items.push(item(
                owner,
                node.span(),
                Key::PatternReference(relation(nodes, group.span, node.span())),
            ));
        }
    }
    SyntaxValue::Items(items.into())
}
