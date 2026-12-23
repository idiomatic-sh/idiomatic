//! Lazy regular-expression pattern extraction and parsing over a finalized `FileColumns`.
//!
//! Zero work is performed during `walk()`. When a surviving rule requests `PatternSyntax`,
//! `PatternChild`, `PatternParse`, or `SourceLocation` on a file carrying regex literals or
//! `RegExp(...)` constructor calls, this module scans the finalized `FileColumns` for carriers and
//! parses them with `oxc_regular_expression`, assigning synthetic pattern node positions in the
//! high-bit namespace starting at `PATTERN_ELEMENT_BASE` (`0xC000_0000`).
use super::super::constants::{EMPTY_PATTERN, NO_FLAGS, PATTERN_ELEMENT_BASE, UNKNOWN_FLAGS};
use super::super::types::{
    Carrier, PatternFlags, PatternForm, PatternLocation, PatternOrigin, PatternReach,
};
use super::SyntaxOxcPassReader;
use crate::domain::file_view::types::{
    CarrierFacts, PatternElementFact, PatternFacts, PatternFlagStatus, PatternFlagText,
    PatternNesting, PatternParentKind, PatternRefusal, SemanticFacts,
};
use crate::domain::nodes::types::Node;
use crate::domain::patterns::constants::REGEXP_CONSTRUCTOR;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::tokens::types::Token;
use oxc_allocator::Allocator;
use oxc_regular_expression::ast::{
    CharacterClass, CharacterClassContents, ClassStringDisjunction, Disjunction, Pattern, Term,
};
use oxc_regular_expression::{ConstructorParser, LiteralParser, Options};
use oxc_span::Span;
use ryo_language::ByteSpan;
use ryo_language::ChildOrdinal;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ToolMessage;
use ryo_language::{PropertyText, TreeLookupServicePort as Lookup};

/// Parent context threaded through recursive flattening of a parsed regular-expression AST.
#[derive(Clone, Copy)]
struct PatternParent {
    /// Carrier literal position in `FileColumns`.
    carrier: Position,
    /// Starting synthetic position (`PATTERN_ELEMENT_BASE`).
    base: Position,
    /// Direct parent position (`carrier` for the root `Pattern`, else parent element id).
    parent: Position,
    /// Whether the direct parent is a `CharacterClassRange`.
    parent_kind: PatternParentKind,
    /// Whether the element is the root `Pattern` or nested beneath one.
    nesting: PatternNesting,
}

/// Appends one flattened `PatternElementFact` in exact pre-order and returns its synthetic id.
fn push_element(
    elements: &mut Vec<PatternElementFact>,
    context: PatternParent,
    ordinal: ChildOrdinal,
    kind: PatternNode,
    span: Span,
    value: Integer,
) -> Position {
    let id = Position::from(
        u32::from(context.base).saturating_add(u32::try_from(elements.len()).unwrap_or(u32::MAX)),
    );
    elements.push(PatternElementFact {
        id,
        carrier: context.carrier,
        parent: context.parent,
        ordinal,
        kind,
        span: ByteSpan {
            start: Offset::from(span.start),
            end: Offset::from(span.end),
        },
        value,
        parent_kind: context.parent_kind,
        nesting: context.nesting,
    });
    id
}

/// Derives the nested child `PatternParent` for elements directly under `id`.
const fn nested(
    context: PatternParent,
    id: Position,
    parent_kind: PatternParentKind,
) -> PatternParent {
    PatternParent {
        carrier: context.carrier,
        base: context.base,
        parent: id,
        parent_kind,
        nesting: PatternNesting::Nested,
    }
}

/// Flattens a parsed `Pattern` into `elements` in exact pre-order.
fn walk_pattern(
    pattern: &Pattern<'_>,
    carrier: Position,
    base: Position,
    elements: &mut Vec<PatternElementFact>,
) {
    let root = PatternParent {
        carrier,
        base,
        parent: carrier,
        parent_kind: PatternParentKind::Other,
        nesting: PatternNesting::Root,
    };
    let zero_ord = ChildOrdinal::from(0_u32);
    let id = push_element(
        elements,
        root,
        zero_ord,
        PatternNode::Pattern,
        pattern.span,
        Integer::from(0_i64),
    );
    walk_disjunction(
        &pattern.body,
        nested(root, id, PatternParentKind::Other),
        zero_ord,
        elements,
    );
}

/// Flattens a `Disjunction` and its `Alternative` children in pre-order.
fn walk_disjunction(
    disjunction: &Disjunction<'_>,
    context: PatternParent,
    ordinal: ChildOrdinal,
    elements: &mut Vec<PatternElementFact>,
) {
    let zero = Integer::from(0_i64);
    let id = push_element(
        elements,
        context,
        ordinal,
        PatternNode::Disjunction,
        disjunction.span,
        zero,
    );
    let child_ctx = nested(context, id, PatternParentKind::Other);
    for (idx, alt) in disjunction.body.iter().enumerate() {
        let alt_id = push_element(
            elements,
            child_ctx,
            ChildOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            PatternNode::Alternative,
            alt.span,
            zero,
        );
        let term_ctx = nested(child_ctx, alt_id, PatternParentKind::Other);
        for (term_idx, term) in alt.body.iter().enumerate() {
            walk_term(
                term,
                term_ctx,
                ChildOrdinal::from(u32::try_from(term_idx).unwrap_or(u32::MAX)),
                elements,
            );
        }
    }
}

/// Flattens one transparent `Term` wrapper in pre-order.
fn walk_term(
    term: &Term<'_>,
    context: PatternParent,
    ordinal: ChildOrdinal,
    elements: &mut Vec<PatternElementFact>,
) {
    let zero = Integer::from(0_i64);
    let zero_ord = ChildOrdinal::from(0_u32);
    let group = match term {
        Term::LookAroundAssertion(it) => {
            Some((PatternNode::LookAroundAssertion, it.span, &it.body))
        }
        Term::CapturingGroup(it) => Some((PatternNode::CapturingGroup, it.span, &it.body)),
        Term::IgnoreGroup(it) => Some((PatternNode::IgnoreGroup, it.span, &it.body)),
        Term::BoundaryAssertion(_)
        | Term::Quantifier(_)
        | Term::Character(_)
        | Term::Dot(_)
        | Term::CharacterClassEscape(_)
        | Term::UnicodePropertyEscape(_)
        | Term::CharacterClass(_)
        | Term::IndexedReference(_)
        | Term::NamedReference(_) => None,
    };
    if let Some((kind, span, body)) = group {
        let id = push_element(elements, context, ordinal, kind, span, zero);
        walk_disjunction(
            body,
            nested(context, id, PatternParentKind::Other),
            zero_ord,
            elements,
        );
        return;
    }
    let (leaf_kind, leaf_span, leaf_value) = match term {
        Term::LookAroundAssertion(_) | Term::CapturingGroup(_) | Term::IgnoreGroup(_) => return,
        Term::Quantifier(it) => {
            let id = push_element(
                elements,
                context,
                ordinal,
                PatternNode::Quantifier,
                it.span,
                zero,
            );
            walk_term(
                &it.body,
                nested(context, id, PatternParentKind::Other),
                zero_ord,
                elements,
            );
            return;
        }
        Term::CharacterClass(it) => {
            walk_character_class(it, context, ordinal, elements);
            return;
        }
        Term::BoundaryAssertion(it) => (PatternNode::BoundaryAssertion, it.span, zero),
        Term::Character(it) => (
            PatternNode::Character,
            it.span,
            Integer::from(i64::from(it.value)),
        ),
        Term::Dot(it) => (PatternNode::Dot, it.span, zero),
        Term::CharacterClassEscape(it) => (PatternNode::CharacterClassEscape, it.span, zero),
        Term::UnicodePropertyEscape(it) => (PatternNode::UnicodePropertyEscape, it.span, zero),
        Term::IndexedReference(it) => (
            PatternNode::IndexedReference,
            it.span,
            Integer::from(i64::from(it.index)),
        ),
        Term::NamedReference(it) => (PatternNode::NamedReference, it.span, zero),
    };
    let _id = push_element(elements, context, ordinal, leaf_kind, leaf_span, leaf_value);
}

/// Flattens a `ClassStringDisjunction` (`\q{...}`) inside a character class in pre-order.
fn walk_class_strings(
    disj: &ClassStringDisjunction<'_>,
    context: PatternParent,
    ordinal: ChildOrdinal,
    elements: &mut Vec<PatternElementFact>,
) {
    let zero = Integer::from(0_i64);
    let disj_id = push_element(
        elements,
        context,
        ordinal,
        PatternNode::ClassStringDisjunction,
        disj.span,
        zero,
    );
    let disj_ctx = nested(context, disj_id, PatternParentKind::Other);
    for (str_idx, string) in disj.body.iter().enumerate() {
        let str_id = push_element(
            elements,
            disj_ctx,
            ChildOrdinal::from(u32::try_from(str_idx).unwrap_or(u32::MAX)),
            PatternNode::ClassString,
            string.span,
            zero,
        );
        let str_ctx = nested(disj_ctx, str_id, PatternParentKind::Other);
        for (ch_idx, ch) in string.body.iter().enumerate() {
            let _ch = push_element(
                elements,
                str_ctx,
                ChildOrdinal::from(u32::try_from(ch_idx).unwrap_or(u32::MAX)),
                PatternNode::Character,
                ch.span,
                Integer::from(i64::from(ch.value)),
            );
        }
    }
}

/// Flattens a `CharacterClass` and its transparent `CharacterClassContents` children in pre-order.
fn walk_character_class(
    class: &CharacterClass<'_>,
    context: PatternParent,
    ordinal: ChildOrdinal,
    elements: &mut Vec<PatternElementFact>,
) {
    let zero = Integer::from(0_i64);
    let id = push_element(
        elements,
        context,
        ordinal,
        PatternNode::CharacterClass,
        class.span,
        zero,
    );
    let child_ctx = nested(context, id, PatternParentKind::Other);
    for (idx, item) in class.body.iter().enumerate() {
        let item_ord = ChildOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let (kind, span, value) = match item {
            CharacterClassContents::CharacterClassRange(range) => {
                let range_id = push_element(
                    elements,
                    child_ctx,
                    item_ord,
                    PatternNode::CharacterClassRange,
                    range.span,
                    zero,
                );
                let range_ctx = nested(child_ctx, range_id, PatternParentKind::Range);
                let _min = push_element(
                    elements,
                    range_ctx,
                    ChildOrdinal::from(0_u32),
                    PatternNode::Character,
                    range.min.span,
                    Integer::from(i64::from(range.min.value)),
                );
                let _max = push_element(
                    elements,
                    range_ctx,
                    ChildOrdinal::from(1_u32),
                    PatternNode::Character,
                    range.max.span,
                    Integer::from(i64::from(range.max.value)),
                );
                continue;
            }
            CharacterClassContents::NestedCharacterClass(nested_class) => {
                walk_character_class(nested_class, child_ctx, item_ord, elements);
                continue;
            }
            CharacterClassContents::ClassStringDisjunction(disj) => {
                walk_class_strings(disj, child_ctx, item_ord, elements);
                continue;
            }
            CharacterClassContents::CharacterClassEscape(it) => {
                (PatternNode::CharacterClassEscape, it.span, zero)
            }
            CharacterClassContents::UnicodePropertyEscape(it) => {
                (PatternNode::UnicodePropertyEscape, it.span, zero)
            }
            CharacterClassContents::Character(it) => (
                PatternNode::Character,
                it.span,
                Integer::from(i64::from(it.value)),
            ),
        };
        let _id = push_element(elements, child_ctx, item_ord, kind, span, value);
    }
}

/// Converts a `FileColumns` `ByteSpan` into an Oxc `Span`.
fn oxc_span_of(tree: &FileColumns, at: Position) -> Span {
    let span = Element::from((tree, at)).span;
    Span::new(u32::from(span.start), u32::from(span.end))
}

/// Collects regex literal carriers (`/.../flags`) directly from `tree.ids_of_kind(Node::Literal)`.
fn collect_literal_carriers<'a>(
    tree: &FileColumns,
    source: NameText<'a>,
    out: &mut Vec<Carrier<'a>>,
) {
    let text = <&str>::from(source);
    for &host in &tree[syntax_types::kind_bits(Kind::Node(Node::Literal))] {
        let span = oxc_span_of(tree, host);
        let from = usize::try_from(span.start).unwrap_or(usize::MAX);
        let to = usize::try_from(span.end).unwrap_or(usize::MAX);
        let Some(raw) = text.get(from..to) else {
            continue;
        };
        if !raw.starts_with('/') {
            continue;
        }
        let Some(last_slash) = raw.rfind('/') else {
            continue;
        };
        if last_slash == 0_usize {
            continue;
        }
        let pattern_start = span.start.saturating_add(1_u32);
        let pattern_end = span
            .start
            .saturating_add(u32::try_from(last_slash).unwrap_or(0_u32));
        let flags_start = pattern_end.saturating_add(1_u32);
        out.push(Carrier {
            host,
            span,
            form: PatternForm::Literal(
                Span::new(pattern_start, pattern_end),
                Span::new(flags_start, span.end),
            ),
        });
    }
}

/// What the library made of the pattern a carrier gives it.
enum PatternOutcome<'a> {
    /// The pattern, parsed.
    Parsed(Pattern<'a>),
    /// What the library refused: its message and where it points.
    Refused {
        /// The library's message.
        message: ToolMessage,
        /// The place the message points at.
        place: PatternLocation,
    },
}

/// A carrier's pattern as the library read it, and how far it is written.
struct ParsedPattern<'a> {
    /// Whether the carrier's pattern is written whole or only when refused.
    reach: PatternReach,
    /// The flags the pattern was read with.
    flags: NameText<'a>,
    /// Where the flags are written, when they are.
    flags_span: PatternLocation,
    /// What the library made of the pattern.
    outcome: PatternOutcome<'a>,
}

/// Parses one carrier's pattern using `oxc_regular_expression`.
fn parse_carrier<'a>(
    allocator: &'a Allocator,
    source: NameText<'a>,
    carrier: &Carrier<'a>,
) -> ParsedPattern<'a> {
    let (flags, flags_span) = match carrier.form {
        PatternForm::Literal(_, span) => (slice(source, span), PatternLocation::Written(span)),
        PatternForm::Constructor(_, flags) | PatternForm::Flags(flags) => match flags {
            PatternFlags::Quoted(span, text) => (text, PatternLocation::Written(span)),
            PatternFlags::Absent => (NameText::from(NO_FLAGS), PatternLocation::Unwritten),
            PatternFlags::Unknown => (NameText::from(UNKNOWN_FLAGS), PatternLocation::Unwritten),
        },
    };
    let (reach, parsed) = match carrier.form {
        PatternForm::Literal(pattern, bare) => {
            let res = LiteralParser::new(
                allocator,
                <&str>::from(slice(source, pattern)),
                Some(<&str>::from(slice(source, bare))),
                Options {
                    pattern_span_offset: pattern.start,
                    flags_span_offset: bare.start,
                },
            )
            .parse();
            (PatternReach::Read, res)
        }
        PatternForm::Constructor(origin, argument) => {
            let reach = match origin {
                PatternOrigin::Global => PatternReach::Read,
                PatternOrigin::Local => PatternReach::Checked,
            };
            let parser = constructor_parser(
                allocator,
                source,
                PatternLocation::Written(carrier.span),
                &argument,
            );
            (reach, parser.parse())
        }
        PatternForm::Flags(argument) => (
            PatternReach::Checked,
            constructor_parser(allocator, source, PatternLocation::Unwritten, &argument).parse(),
        ),
    };
    let outcome = match parsed {
        Ok(pattern) => PatternOutcome::Parsed(pattern),
        Err(error) => PatternOutcome::Refused {
            message: ToolMessage::from(error.to_string()),
            place: error
                .labels
                .as_slice()
                .first()
                .map_or(PatternLocation::Unwritten, |label| {
                    PatternLocation::Written(Span::new(
                        label.offset(),
                        label.offset().saturating_add(label.len()),
                    ))
                }),
        },
    };
    ParsedPattern {
        reach,
        flags,
        flags_span,
        outcome,
    }
}

impl<I, T, L: Lookup> SyntaxOxcPassReader<'_, I, T, L> {
    /// Read the semantic property associated with a source-backed terminal.
    fn decoded_token<'a>(&self, tree: &'a FileColumns, at: Position) -> PropertyText<'a> {
        self.lookup.property_of(
            tree,
            Element::from((tree, at)).parent,
            crate::domain::syntax::constants::COOKED_VALUE,
        )
    }

    /// Decoded value of a `Node::Literal` string literal at `at`, if it is a quoted string literal.
    fn string_literal_value<'a>(&self, tree: &'a FileColumns, at: Position) -> PropertyText<'a> {
        if syntax_types::kind_of(Element::from((tree, at)).kind) != Kind::Node(Node::Literal) {
            return PropertyText::Unrecorded;
        }
        let Some(token) = Element::from((tree, at))
            .children
            .iter()
            .copied()
            .find(|&child| {
                syntax_types::kind_of(Element::from((tree, child)).kind)
                    == Kind::Token(Token::String)
            })
        else {
            return PropertyText::Unrecorded;
        };
        self.decoded_token(tree, token)
    }

    /// Identifier name of a `Node::Identifier` at `at` (preferring decoded spelling over raw slice).
    fn identifier_name<'a>(
        &self,
        tree: &'a FileColumns,
        source: NameText<'a>,
        at: Position,
    ) -> PropertyText<'a> {
        if syntax_types::kind_of(Element::from((tree, at)).kind) != Kind::Node(Node::Identifier) {
            return PropertyText::Unrecorded;
        }
        if let Some(tok) = Element::from((tree, at))
            .children
            .iter()
            .copied()
            .find(|&child| {
                matches!(
                    syntax_types::kind_of(Element::from((tree, child)).kind),
                    Kind::Token(Token::Identifier | Token::Keyword)
                )
            })
            && let PropertyText::Recorded(text) = self.decoded_token(tree, tok)
        {
            return PropertyText::Recorded(text);
        }
        let span = Element::from((tree, at)).span;
        let Ok(from) = usize::try_from(u32::from(span.start)) else {
            return PropertyText::Unrecorded;
        };
        let Ok(to) = usize::try_from(u32::from(span.end)) else {
            return PropertyText::Unrecorded;
        };
        <&str>::from(source)
            .get(from..to)
            .map_or(PropertyText::Unrecorded, |text| {
                PropertyText::Recorded(NameText::from(text))
            })
    }

    /// Collects `RegExp(...)` and `new RegExp(...)` constructor carriers from `tree`.
    fn collect_constructor_carriers<'a>(
        &self,
        tree: &'a FileColumns,
        source: NameText<'a>,
        semantics: &SemanticFacts,
        out: &mut Vec<Carrier<'a>>,
    ) {
        let call_ids = &tree[syntax_types::kind_bits(Kind::Node(Node::CallExpression))];
        let new_ids = &tree[syntax_types::kind_bits(Kind::Node(Node::NewExpression))];
        for &call in call_ids.iter().chain(new_ids.iter()) {
            let mut ast_children =
                Element::from((tree, call))
                    .children
                    .iter()
                    .copied()
                    .filter(|&child| {
                        matches!(
                            syntax_types::kind_of(Element::from((tree, child)).kind),
                            Kind::Node(_)
                        )
                    });
            let Some(callee) = ast_children.next() else {
                continue;
            };
            if !matches!(self.identifier_name(tree, source, callee), PropertyText::Recorded(name) if <&str>::from(name) == REGEXP_CONSTRUCTOR)
            {
                continue;
            }
            let mut args = ast_children.filter(|&child| {
                syntax_types::kind_of(Element::from((tree, child)).kind)
                    != Kind::Node(Node::TSTypeParameterInstantiation)
            });
            let Some(first_arg) = args.next() else {
                continue;
            };
            let second_arg = args.next();
            let flags = match second_arg {
                None => PatternFlags::Absent,
                Some(pos) => match self.string_literal_value(tree, pos) {
                    PropertyText::Recorded(text) => {
                        PatternFlags::Quoted(oxc_span_of(tree, pos), text)
                    }
                    PropertyText::Unrecorded => PatternFlags::Unknown,
                },
            };
            if matches!(
                self.string_literal_value(tree, first_arg),
                PropertyText::Recorded(_)
            ) {
                let global = match semantics
                    .references
                    .binary_search_by_key(&callee, |entry| entry.at)
                {
                    Ok(index) => semantics
                        .references
                        .get(index)
                        .is_some_and(|entry| entry.declaration.is_none()),
                    Err(_) => false,
                };
                let origin = if global {
                    PatternOrigin::Global
                } else {
                    PatternOrigin::Local
                };
                out.push(Carrier {
                    host: first_arg,
                    span: oxc_span_of(tree, first_arg),
                    form: PatternForm::Constructor(origin, flags),
                });
            } else if let (Some(flags_pos), PatternFlags::Quoted(flags_span, _)) =
                (second_arg, flags)
            {
                out.push(Carrier {
                    host: flags_pos,
                    span: flags_span,
                    form: PatternForm::Flags(flags),
                });
            } else {
                // Non-string first argument with no static flags literal produces no carrier.
            }
        }
    }

    /// Scans `tree` for regex carriers, parses each with `oxc_regular_expression`, and populates `out`.
    fn collect_patterns(
        &self,
        source: NameText<'_>,
        tree: &FileColumns,
        semantics: &SemanticFacts,
        out: &mut PatternFacts,
    ) {
        out.carriers.clear();
        out.elements.clear();
        let mut carriers = Vec::new();
        collect_literal_carriers(tree, source, &mut carriers);
        self.collect_constructor_carriers(tree, source, semantics, &mut carriers);
        if carriers.is_empty() {
            return;
        }
        carriers.sort_unstable_by_key(|carrier| carrier.host);
        let base = Position::from(PATTERN_ELEMENT_BASE);
        let allocator = Allocator::default();
        for carrier in &carriers {
            let read = parse_carrier(&allocator, source, carrier);
            if read.reach == PatternReach::Checked
                && matches!(read.outcome, PatternOutcome::Parsed(_))
            {
                continue;
            }
            let mut fact = CarrierFacts {
                host: carrier.host,
                flags: PatternFlagText(<&str>::from(read.flags).to_owned()),
                refusal: None,
                flag_status: PatternFlagStatus::Accepted,
                place: None,
            };
            match &read.outcome {
                PatternOutcome::Parsed(pattern) => {
                    walk_pattern(pattern, carrier.host, base, &mut out.elements);
                }
                PatternOutcome::Refused { message, place } => {
                    fact.flag_status = if matches!((*place,read.flags_span),(PatternLocation::Written(at),PatternLocation::Written(flags)) if flags.contains_inclusive(at))
                    {
                        PatternFlagStatus::Refused
                    } else {
                        PatternFlagStatus::Accepted
                    };
                    fact.refusal = Some(PatternRefusal(message.as_ref().to_owned()));
                    if let PatternLocation::Written(place) = place {
                        fact.place = Some(ByteSpan {
                            start: Offset::from(place.start),
                            end: Offset::from(place.end),
                        });
                    }
                }
            }
            out.carriers.push(fact);
        }
    }
}

/// The parser of the pattern string a call of `RegExp` is given at `pattern`, or of an empty one when it is given none.
fn constructor_parser<'a>(
    allocator: &'a Allocator,
    source: NameText<'a>,
    pattern: PatternLocation,
    flags: &PatternFlags<'a>,
) -> ConstructorParser<'a> {
    let (flags_text, flags_start) = match flags {
        PatternFlags::Quoted(span, _) => (Some(<&str>::from(slice(source, *span))), span.start),
        PatternFlags::Absent | PatternFlags::Unknown => (None, 0_u32),
    };
    let (pattern_text, pattern_start) = match pattern {
        PatternLocation::Unwritten => (EMPTY_PATTERN, 0_u32),
        PatternLocation::Written(span) => (<&str>::from(slice(source, span)), span.start),
    };
    ConstructorParser::new(
        allocator,
        pattern_text,
        flags_text,
        Options {
            pattern_span_offset: pattern_start,
            flags_span_offset: flags_start,
        },
    )
}

/// The text of the source at `span`; empty where the span is not of it.
fn slice(source: NameText<'_>, span: Span) -> NameText<'_> {
    NameText::from(
        <&str>::from(source)
            .get(
                usize::try_from(span.start).unwrap_or(usize::MAX)
                    ..usize::try_from(span.end).unwrap_or(usize::MAX),
            )
            .unwrap_or_default(),
    )
}

/// The Oxc adapter's patterns pass over one file.
pub(in super::super) trait PatternCollectionServicePort {
    /// Collect the regular-expression patterns requested for one file.
    fn pattern_facts(
        &self,
        bytes: ByteSlice<'_>,
        tree: &FileColumns,

        semantics: &SemanticFacts,
        out: &mut PatternFacts,
    );
}

impl<I: Instruments, T: Trees, L: Lookup> PatternCollectionServicePort
    for SyntaxOxcPassReader<'_, I, T, L>
{
    fn pattern_facts(
        &self,
        bytes: ByteSlice<'_>,
        tree: &FileColumns,

        semantics: &SemanticFacts,
        out: &mut PatternFacts,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcPassReader.pattern_facts)
        )));
        self.collect_patterns(self.source.readable_text(bytes).0, tree, semantics, out);
        self.instruments.leave(mark, &[]);
    }
}
