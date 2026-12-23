//! Project the requested structural facts from a single parsed pattern.
use super::super::constants as words;
use super::{NativeReader, PatternReader, Visitors};
use super::{PatternBody, PatternCarrier, PatternInput};
use oxc_regular_expression::ast::{
    Character, CharacterClassContents, CharacterKind, LookAroundAssertionKind as Assertion,
};
use oxc_regular_expression::{
    ConstructorParser, LiteralParser,
    visit::{RegExpAstKind, Visit},
};
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, FactRequest, FactValue, SyntaxItem, SyntaxItemKey as Key, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    PatternClass, PatternReference, PatternSequence, PatternStatus,
};
use ryo_language::{ByteSpan, SyntaxProperty as Property};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory as _};
/// Borrowed source text.
type Spelling = str;
impl<'a> Visit<'a> for PatternReader<'_, RegExpAstKind<'a>> {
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
    let mut reverse = false;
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
                reverse = matches!(
                    assertion.kind,
                    Assertion::Lookbehind | Assertion::NegativeLookbehind
                );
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
    if reverse && group.end <= reference.start {
        PatternReference::Backward
    } else if !reverse && reference.end <= group.start {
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
    let mut previous = None;
    let mut prefix = None;
    for part in body {
        let CharacterClassContents::Character(next) = part else {
            previous = None;
            prefix = None;
            continue;
        };
        if let Some(left) = previous {
            let left: &Character = left;
            let category = match (left.value, next.value) {
                (0xd800..=0xdbff, 0xdc00..=0xdfff) => Some(PatternSequence::SurrogatePair),
                (0x1f1e6..=0x1f1ff, 0x1f1e6..=0x1f1ff) => Some(PatternSequence::RegionalIndicator),
                (_, 0x1f3fb..=0x1f3ff) => Some(PatternSequence::EmojiModifier),
                _ if !mark(left) && mark(next) => Some(PatternSequence::CombiningMark),
                _ => None,
            };
            if let Some(category) = category {
                out.push(item(
                    owner,
                    Span::new(left.span.start, next.span.end),
                    Key::PatternSequence(category),
                ));
            }
            if left.value == 0x200d
                && let Some(start) = prefix
            {
                out.push(item(
                    owner,
                    Span::new(start, next.span.end),
                    Key::PatternSequence(PatternSequence::JoinedCluster),
                ));
            }
            prefix = Some(left.span.start);
        }
        previous = Some(next);
    }
}

/// Parse and collect selected pattern columns.
pub(super) trait PatternFactsServicePort {
    /// Parse once per requested carrier and project only subscribed columns.
    fn pattern(
        &self,
        source: &Spelling,
        owner: Span,
        input: &PatternInput<'_>,
        group: &mut [FactRequest],
    );
}
impl<I, V, H> PatternFactsServicePort for NativeReader<'_, '_, I, V, H> {
    /// Parse once per requested carrier and project only subscribed columns.
    fn pattern(
        &self,
        source: &Spelling,
        owner: Span,
        input: &PatternInput<'_>,
        group: &mut [FactRequest],
    ) {
        let flag_start = input.options.flags_span_offset;
        let quoted = match input.carrier {
            PatternCarrier::WithFlags(raw) => Some(raw),
            PatternCarrier::Literal | PatternCarrier::Constructor => None,
        };
        let parsed = match input.carrier {
            PatternCarrier::Literal => {
                LiteralParser::new(self.arena, input.body, Some(input.flags), input.options).parse()
            }
            PatternCarrier::Constructor | PatternCarrier::WithFlags(_) => {
                ConstructorParser::new(self.arena, input.body, quoted, input.options).parse()
            }
        };
        let mut leaves = Vec::new();
        let mut issues = Vec::new();
        let status = match &parsed {
            Ok(pattern) => {
                if group.iter().any(|read| {
                    matches!(
                        read.property,
                        Property::PatternClass
                            | Property::PatternCharacter
                            | Property::PatternSequence
                            | Property::PatternReference
                    )
                }) {
                    <Self as Visitors>::Pattern::from(&mut leaves).visit_pattern(pattern);
                }
                PatternStatus::Valid
            }
            Err(error) => {
                let mut status = PatternStatus::Malformed;
                if let Some(label) = error.labels.as_slice().first() {
                    let start = label.offset();
                    if quoted.is_some_and(|raw| {
                        start >= flag_start
                            && usize::try_from(start - flag_start)
                                .is_ok_and(|offset| offset < raw.len())
                    }) {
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
        for read in group {
            if let Ok(value) = project(
                read.property,
                source,
                owner,
                input,
                &leaves,
                status,
                &issues,
            ) {
                read.value = FactValue::Ready(value);
            }
        }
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
            if raw.starts_with(words::HEX_ESCAPE) {
                CharacterEscape::Hex
            } else if raw.starts_with(words::UNICODE_ESCAPE) {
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
    input: &PatternInput<'_>,
    nodes: &[RegExpAstKind<'_>],
    status: PatternStatus,
    issues: &[SyntaxItem],
) -> Result<SyntaxValue, Property> {
    let mut items = Vec::new();
    let result = match property {
        Property::PatternStatus
            if input.body_kind == PatternBody::Static
                || status == PatternStatus::MalformedFlags =>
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
        let capture = if let RegExpAstKind::IndexedReference(reference) = node {
            usize::try_from(reference.index)
                .map_or(None, |index| index.checked_sub(1))
                .and_then(|index| groups.get(index))
        } else if let RegExpAstKind::NamedReference(reference) = node {
            groups
                .iter()
                .find(|group| group.name == Some(reference.name))
        } else {
            continue;
        };
        if let Some(group) = capture {
            items.push(item(
                owner,
                node.span(),
                Key::PatternReference(relation(nodes, group.span, node.span())),
            ));
        }
    }
    SyntaxValue::Items(items.into())
}
