//! Lazy regular-expression pattern extraction and parsing over a finalized `FileColumns`.
//!
//! Zero work is performed during `walk()`. When a surviving rule requests `PatternSyntax`,
//! `PatternChild`, `PatternParse`, or `SourceLocation` on a file carrying regex literals or
//! `RegExp(...)` constructor calls, this module scans the finalized `FileColumns` for carriers and
//! parses them with `oxc_regular_expression`, assigning synthetic pattern node positions in the
//! high-bit namespace starting at `PATTERN_ELEMENT_BASE` (`0xC000_0000`).
use super::super::constants::{EMPTY_PATTERN, NO_FLAGS, PATTERN_ELEMENT_BASE, UNKNOWN_FLAGS};
use super::super::types::{Carrier, PatternFlags, PatternForm, PatternOrigin, PatternReach};
use super::SyntaxOxcPassReader;
use crate::domain::file_view::types::{
    CarrierFacts, PatternElementFact, PatternFacts, PatternFlagStatus, PatternFlagText,
    PatternNesting, PatternParentKind, PatternRefusal, SemanticFacts, TokenOrdinal, TokenSpellings,
};
use crate::domain::nodes::types::Node;
use crate::domain::patterns::constants::REGEXP_CONSTRUCTOR;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::tokens::types::Token;
use oxc_allocator::Allocator;
use oxc_regular_expression::ast::Pattern;
use oxc_regular_expression::visit::{RegExpAstKind, Visit};
use oxc_regular_expression::{ConstructorParser, LiteralParser, Options};
use oxc_span::{GetSpan as _, Span};
use ryo_language::ByteSpan;
use ryo_language::ChildOrdinal;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ToolMessage;

/// Maps an `oxc_regular_expression` AST node kind onto a domain `PatternNode`.
fn pattern_node(kind: RegExpAstKind<'_>) -> Option<PatternNode> {
    Some(match kind {
        RegExpAstKind::Pattern(_) => PatternNode::Pattern,
        RegExpAstKind::Disjunction(_) => PatternNode::Disjunction,
        RegExpAstKind::Alternative(_) => PatternNode::Alternative,
        RegExpAstKind::Term(_) | RegExpAstKind::CharacterClassContents(_) => return None,
        RegExpAstKind::LookAroundAssertion(_) => PatternNode::LookAroundAssertion,
        RegExpAstKind::Quantifier(_) => PatternNode::Quantifier,
        RegExpAstKind::CapturingGroup(_) => PatternNode::CapturingGroup,
        RegExpAstKind::IgnoreGroup(_) => PatternNode::IgnoreGroup,
        RegExpAstKind::BoundaryAssertion(_) => PatternNode::BoundaryAssertion,
        RegExpAstKind::Character(_) => PatternNode::Character,
        RegExpAstKind::Dot(_) => PatternNode::Dot,
        RegExpAstKind::CharacterClassEscape(_) => PatternNode::CharacterClassEscape,
        RegExpAstKind::UnicodePropertyEscape(_) => PatternNode::UnicodePropertyEscape,
        RegExpAstKind::CharacterClass(_) => PatternNode::CharacterClass,
        RegExpAstKind::CharacterClassRange(_) => PatternNode::CharacterClassRange,
        RegExpAstKind::CharacterClassStringDisjunction(_) => PatternNode::ClassStringDisjunction,
        RegExpAstKind::CharacterClassString(_) => PatternNode::ClassString,
        RegExpAstKind::IndexedReference(_) => PatternNode::IndexedReference,
        RegExpAstKind::NamedReference(_) => PatternNode::NamedReference,
    })
}

/// Decodes the token at `token_pos` from `decoded`, if present.
fn decoded_token<'a>(
    tree: &FileColumns,
    decoded: &'a TokenSpellings,
    token_pos: Position,
) -> Option<NameText<'a>> {
    let Ok(index) = usize::try_from(u32::from(token_pos)) else {
        return None;
    };
    let ordinal = index.checked_sub(usize::from(FileSummary::from(tree).nodes))?;
    let Ok(ordinal_u32) = u32::try_from(ordinal) else {
        return None;
    };
    let Ok(found) = decoded
        .places
        .binary_search_by_key(&TokenOrdinal(ordinal_u32), |entry| entry.token)
    else {
        return None;
    };
    let entry = *decoded.places.get(found)?;
    let Ok(from) = usize::try_from(u32::from(entry.start)) else {
        return None;
    };
    let Ok(to) = usize::try_from(u32::from(entry.end)) else {
        return None;
    };
    decoded.texts.0.get(from..to).map(NameText::from)
}

/// Decoded value of a `Node::Literal` string literal at `at`, if it is a quoted string literal.
fn string_literal_value<'a>(
    tree: &FileColumns,
    decoded: &'a TokenSpellings,
    at: Position,
) -> Option<NameText<'a>> {
    if syntax_types::kind_of(Element::from((tree, at)).kind) != Kind::Node(Node::Literal) {
        return None;
    }
    let token = Element::from((tree, at))
        .children
        .iter()
        .copied()
        .find(|&child| {
            syntax_types::kind_of(Element::from((tree, child)).kind) == Kind::Token(Token::String)
        })?;
    decoded_token(tree, decoded, token)
}

/// Identifier name of a `Node::Identifier` at `at` (preferring decoded spelling over raw slice).
fn identifier_name<'a>(
    tree: &FileColumns,
    source: NameText<'a>,
    decoded: &'a TokenSpellings,
    at: Position,
) -> Option<NameText<'a>> {
    if syntax_types::kind_of(Element::from((tree, at)).kind) != Kind::Node(Node::Identifier) {
        return None;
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
        && let Some(text) = decoded_token(tree, decoded, tok)
    {
        return Some(text);
    }
    let span = Element::from((tree, at)).span;
    let Ok(from) = usize::try_from(u32::from(span.start)) else {
        return None;
    };
    let Ok(to) = usize::try_from(u32::from(span.end)) else {
        return None;
    };
    <&str>::from(source).get(from..to).map(NameText::from)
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
            form: PatternForm::Literal(Span::new(pattern_start, pattern_end)),
            flags: PatternFlags::Bare(Span::new(flags_start, span.end)),
        });
    }
}

/// Collects `RegExp(...)` and `new RegExp(...)` constructor carriers from `tree`.
fn collect_constructor_carriers<'a>(
    tree: &FileColumns,
    source: NameText<'a>,
    decoded: &'a TokenSpellings,
    semantics: Option<&SemanticFacts>,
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
        if identifier_name(tree, source, decoded, callee)
            .is_none_or(|name| <&str>::from(name) != REGEXP_CONSTRUCTOR)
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
            Some(pos) => match string_literal_value(tree, decoded, pos) {
                Some(text) => PatternFlags::Quoted(oxc_span_of(tree, pos), text),
                None => PatternFlags::Unknown,
            },
        };
        if string_literal_value(tree, decoded, first_arg).is_some() {
            let global = semantics.is_some_and(|sem| {
                match sem
                    .references
                    .binary_search_by_key(&callee, |entry| entry.at)
                {
                    Ok(idx) => sem
                        .references
                        .get(idx)
                        .is_some_and(|entry| entry.declaration.is_none()),
                    Err(_) => false,
                }
            });
            let origin = if global {
                PatternOrigin::Global
            } else {
                PatternOrigin::Local
            };
            out.push(Carrier {
                host: first_arg,
                span: oxc_span_of(tree, first_arg),
                form: PatternForm::Constructor(origin),
                flags,
            });
        } else if let (Some(flags_pos), PatternFlags::Quoted(flags_span, _)) = (second_arg, flags) {
            out.push(Carrier {
                host: flags_pos,
                span: flags_span,
                form: PatternForm::Flags,
                flags,
            });
        } else {
            // Non-string first argument with no static flags literal produces no carrier.
        }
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
        place: Option<Span>,
    },
}

/// A carrier's pattern as the library read it, and how far it is written.
struct ParsedPattern<'a> {
    /// Whether the carrier's pattern is written whole or only when refused.
    reach: PatternReach,
    /// The flags the pattern was read with.
    flags: NameText<'a>,
    /// Where the flags are written, when they are.
    flags_span: Option<Span>,
    /// What the library made of the pattern.
    outcome: PatternOutcome<'a>,
}

/// Parses one carrier's pattern using `oxc_regular_expression`.
fn parse_carrier<'a>(
    allocator: &'a Allocator,
    source: NameText<'a>,
    carrier: &Carrier<'a>,
) -> Option<ParsedPattern<'a>> {
    let (flags, flags_span) = match carrier.flags {
        PatternFlags::Bare(span) => (slice(source, span), Some(span)),
        PatternFlags::Quoted(span, text) => (text, Some(span)),
        PatternFlags::Absent => (NameText::from(NO_FLAGS), None),
        PatternFlags::Unknown => (NameText::from(UNKNOWN_FLAGS), None),
    };
    let (reach, parsed) = match carrier.form {
        PatternForm::Literal(pattern) => {
            let PatternFlags::Bare(bare) = carrier.flags else {
                return None;
            };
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
        PatternForm::Constructor(origin) => {
            let reach = match origin {
                PatternOrigin::Global => PatternReach::Read,
                PatternOrigin::Local => PatternReach::Checked,
            };
            let parser = constructor_parser(allocator, source, Some(carrier.span), &carrier.flags);
            (reach, parser.parse())
        }
        PatternForm::Flags => (
            PatternReach::Checked,
            constructor_parser(allocator, source, None, &carrier.flags).parse(),
        ),
    };
    let outcome =
        match parsed {
            Ok(pattern) => PatternOutcome::Parsed(pattern),
            Err(error) => PatternOutcome::Refused {
                message: ToolMessage::from(error.to_string()),
                place: error.labels.as_slice().first().map(|label| {
                    Span::new(label.offset(), label.offset().saturating_add(label.len()))
                }),
            },
        };
    Some(ParsedPattern {
        reach,
        flags,
        flags_span,
        outcome,
    })
}

/// Open pattern element frame used while collecting synthetic `PatternElementFact`s in pre-order.
struct OpenPatternFrame {
    /// Synthetic position of the open pattern element.
    id: Position,
    /// Whether this open element is a `CharacterClassRange`.
    parent_kind: PatternParentKind,
    /// Next direct child ordinal to assign.
    next_ordinal: ChildOrdinal,
}

/// Visits a parsed `oxc_regular_expression::ast::Pattern` and appends `PatternElementFact`s in
/// exact pre-order with synthetic positions starting at `base`.
struct PatternElementCollector<'out> {
    /// Carrier literal position in `FileColumns`.
    carrier: Position,
    /// Starting synthetic position (`PATTERN_ELEMENT_BASE`).
    base: Position,
    /// Destination flat pre-order element buffer.
    elements: &'out mut Vec<PatternElementFact>,
    /// Stack of currently open ancestor pattern elements.
    open: Vec<OpenPatternFrame>,
}

impl<'a> Visit<'a> for PatternElementCollector<'_> {
    fn enter_node(&mut self, kind: RegExpAstKind<'a>) {
        let Some(node) = pattern_node(kind) else {
            return;
        };
        let id = Position::from(
            u32::from(self.base)
                .saturating_add(u32::try_from(self.elements.len()).unwrap_or(u32::MAX)),
        );
        let (parent, parent_kind, ordinal, nesting) = if let Some(top) = self.open.last_mut() {
            let ord = top.next_ordinal;
            top.next_ordinal = ChildOrdinal::from(u32::from(ord).saturating_add(1_u32));
            (top.id, top.parent_kind, ord, PatternNesting::Nested)
        } else {
            (
                self.carrier,
                PatternParentKind::Other,
                ChildOrdinal::from(0_u32),
                PatternNesting::Root,
            )
        };
        let value = Integer::from(if let RegExpAstKind::Character(character) = kind {
            i64::from(character.value)
        } else if let RegExpAstKind::IndexedReference(reference) = kind {
            i64::from(reference.index)
        } else {
            0_i64
        });
        let span = kind.span();
        self.elements.push(PatternElementFact {
            id,
            carrier: self.carrier,
            parent,
            ordinal,
            kind: node,
            span: ByteSpan {
                start: Offset::from(span.start),
                end: Offset::from(span.end),
            },
            value,
            parent_kind,
            nesting,
        });
        self.open.push(OpenPatternFrame {
            id,
            parent_kind: if node == PatternNode::CharacterClassRange {
                PatternParentKind::Range
            } else {
                PatternParentKind::Other
            },
            next_ordinal: ChildOrdinal::from(0_u32),
        });
    }

    fn leave_node(&mut self, kind: RegExpAstKind<'a>) {
        if pattern_node(kind).is_some() {
            let _popped = self.open.pop();
        }
    }
}

/// Scans `tree` for regex carriers, parses each with `oxc_regular_expression`, and populates `out`.
fn collect_patterns(
    source: NameText<'_>,
    tree: &FileColumns,
    decoded: &TokenSpellings,
    semantics: Option<&SemanticFacts>,
    out: &mut PatternFacts,
) {
    out.carriers.clear();
    out.elements.clear();
    let mut carriers = Vec::new();
    collect_literal_carriers(tree, source, &mut carriers);
    collect_constructor_carriers(tree, source, decoded, semantics, &mut carriers);
    if carriers.is_empty() {
        return;
    }
    carriers.sort_unstable_by_key(|carrier| carrier.host);
    let base = Position::from(PATTERN_ELEMENT_BASE);
    let allocator = Allocator::default();
    let mut open = Vec::with_capacity(16_usize);
    for carrier in &carriers {
        let Some(read) = parse_carrier(&allocator, source, carrier) else {
            continue;
        };
        if read.reach == PatternReach::Checked && matches!(read.outcome, PatternOutcome::Parsed(_))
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
                open.clear();
                let mut collector = PatternElementCollector {
                    carrier: carrier.host,
                    base,
                    elements: &mut out.elements,
                    open: std::mem::take(&mut open),
                };
                collector.visit_pattern(pattern);
                open = collector.open;
            }
            PatternOutcome::Refused { message, place } => {
                fact.flag_status = if place
                    .zip(read.flags_span)
                    .is_some_and(|(place, flags)| flags.contains_inclusive(place))
                {
                    PatternFlagStatus::Refused
                } else {
                    PatternFlagStatus::Accepted
                };
                fact.refusal = Some(PatternRefusal(message.as_ref().to_owned()));
                fact.place = place.map(|place| ByteSpan {
                    start: Offset::from(place.start),
                    end: Offset::from(place.end),
                });
            }
        }
        out.carriers.push(fact);
    }
}

/// The parser of the pattern string a call of `RegExp` is given at `pattern`, or of an empty one when it is given none.
fn constructor_parser<'a>(
    allocator: &'a Allocator,
    source: NameText<'a>,
    pattern: Option<Span>,
    flags: &PatternFlags<'a>,
) -> ConstructorParser<'a> {
    let (flags_text, flags_start) = match flags {
        PatternFlags::Quoted(span, _) => (Some(<&str>::from(slice(source, *span))), span.start),
        PatternFlags::Bare(_) | PatternFlags::Absent | PatternFlags::Unknown => (None, 0_u32),
    };
    let (pattern_text, pattern_start) = pattern.map_or((EMPTY_PATTERN, 0_u32), |span| {
        (<&str>::from(slice(source, span)), span.start)
    });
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
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    );
}

impl<I: Instruments, T: Trees> PatternCollectionServicePort for SyntaxOxcPassReader<'_, I, T> {
    fn pattern_facts(
        &self,
        bytes: ByteSlice<'_>,
        tree: &FileColumns,
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcPassReader.pattern_facts)
        )));
        collect_patterns(
            self.source.readable_text(bytes).0,
            tree,
            decoded,
            semantics,
            out,
        );
        self.instruments.leave(mark, &[]);
    }
}
