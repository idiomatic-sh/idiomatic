//! The patterns of the adapter: which elements carry a regular-expression pattern, and the trees `oxc_regular_expression` parses of
//! them, written under each carrier with the properties the domain reads.

use super::super::arena::service::{intern_text, pooled_text};
use super::super::constants::{EMPTY_PATTERN, NO_FLAGS, PATTERN_CONSTRUCTOR, UNKNOWN_FLAGS};
use super::super::projection::service::declaration_start;
use super::super::types::{
    Carrier, CarrierIndex, Carries, Hosting, PatternFlags, PatternForm, PatternOrigin,
    PatternReach, TextPool, VisitorStack,
};
use crate::domain::file_view::types::{
    CarrierFacts, PatternFlagStatus, PatternFlagText, PatternRefusal,
};
use crate::domain::syntax::constants::PATTERN_VALUE;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::outbound::syntax::types::PatternWant;
use oxc_allocator::Allocator;
use oxc_ast::{
    AstKind,
    ast::{Argument, Expression},
};
use oxc_regular_expression::{
    ConstructorParser, LiteralParser, Options,
    visit::{RegExpAstKind, Visit},
};
use oxc_span::{GetSpan as _, Span};
use ryo_language::{
    ByteSpan, EmbeddedMapping, EmbeddedText, FieldCode, FileTreeWriter, NameText, Offset,
    ToolMessage, TreeWrite as _,
};

/// The kind of pattern element the library's node is; nothing for the library's wrappers.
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

/// Notes the string a call of `RegExp` takes first as a possible carrier, with the flags its second argument gives.
pub(in super::super) fn constructed(projection: &mut VisitorStack<'_>, kind: AstKind<'_>) {
    if projection.patterns == PatternWant::Omitted {
        return;
    }
    let (callee, arguments) = if let AstKind::CallExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else if let AstKind::NewExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else {
        return;
    };
    let Expression::Identifier(name) = callee else {
        return;
    };
    if name.name != PATTERN_CONSTRUCTOR {
        return;
    }
    let flags = match arguments.get(1) {
        None => PatternFlags::Absent,
        Some(Argument::StringLiteral(flags)) => {
            let range = intern_text(&mut projection.arena, NameText::from(flags.value.as_str()));
            PatternFlags::Quoted(flags.span, range)
        }
        Some(_) => PatternFlags::Unknown,
    };
    let (span, form) = match (arguments.first(), &flags) {
        (Some(Argument::StringLiteral(pattern)), _) => {
            let global = name.reference_id.get().is_some_and(|reference| {
                projection
                    .scoping
                    .as_ref()
                    .is_some_and(|scoping| declaration_start(scoping, reference).is_none())
            });
            let origin = if global {
                PatternOrigin::Global
            } else {
                PatternOrigin::Local
            };
            (pattern.span, PatternForm::Constructor(origin))
        }
        (Some(_), PatternFlags::Quoted(span, _)) => (*span, PatternForm::Flags),
        _ => return,
    };
    projection.arena.carriers.push(Carrier {
        span,
        form,
        flags,
        host: Hosting::Unwritten,
    });
    projection
        .pending
        .push(CarrierIndex(projection.arena.carriers.len() - 1_usize));
}

/// Whether the node the walk enters carries a pattern.
pub(in super::super) fn carried(projection: &mut VisitorStack<'_>, kind: AstKind<'_>) -> Carries {
    if projection.patterns == PatternWant::Omitted {
        return Carries::Nothing;
    }
    if let AstKind::RegExpLiteral(literal) = kind {
        let start = literal.span.start.saturating_add(1_u32);
        let end =
            start.saturating_add(u32::try_from(literal.regex.pattern.text.len()).unwrap_or(0_u32));
        projection.arena.carriers.push(Carrier {
            span: literal.span,
            form: PatternForm::Literal(Span::new(start, end)),
            flags: PatternFlags::Bare(Span::new(end.saturating_add(1_u32), literal.span.end)),
            host: Hosting::Unwritten,
        });
        Carries::Pattern(CarrierIndex(projection.arena.carriers.len() - 1_usize))
    } else if let AstKind::StringLiteral(literal) = kind
        && projection.pending.last().is_some_and(|index| {
            projection
                .arena
                .carriers
                .get(index.0)
                .is_some_and(|carrier| carrier.span == literal.span)
        })
        && let Some(index) = projection.pending.pop()
    {
        Carries::Pattern(index)
    } else {
        Carries::Nothing
    }
}

/// What the library made of the pattern a carrier gives it.
pub(in super::super) enum PatternOutcome<'a> {
    /// The pattern, parsed.
    Parsed(oxc_regular_expression::ast::Pattern<'a>),
    /// What the library refused: its message and where it points.
    Refused {
        /// The library's message.
        message: ToolMessage,
        /// The place the message points at.
        place: Option<Span>,
    },
}

/// A carrier's pattern as the library read it, and how far it is written.
pub(in super::super) struct ParsedPattern<'a> {
    /// Whether the carrier's pattern is written whole or only when refused.
    pub(in super::super) reach: PatternReach,
    /// The flags the pattern was read with.
    pub(in super::super) flags: NameText<'a>,
    /// Where the flags are written, when they are.
    pub(in super::super) flags_span: Option<Span>,
    /// What the library made of the pattern.
    pub(in super::super) outcome: PatternOutcome<'a>,
}

/// Reads the pattern of one carrier with the library; none for a carrier that gives it no pattern to read.
pub(in super::super) fn parsed<'a>(
    allocator: &'a Allocator,
    source: NameText<'a>,
    carrier: &Carrier,
    text_pool: &'a TextPool,
) -> Option<ParsedPattern<'a>> {
    let (flags, flags_span) = match carrier.flags {
        PatternFlags::Bare(span) => (slice(source, span), Some(span)),
        PatternFlags::Quoted(span, range) => (pooled_text(text_pool, range), Some(span)),
        PatternFlags::Absent => (NameText::from(NO_FLAGS), None),
        PatternFlags::Unknown => (NameText::from(UNKNOWN_FLAGS), None),
    };
    let (reach, parsed) = match carrier.form {
        PatternForm::Literal(pattern) => {
            let PatternFlags::Bare(bare) = carrier.flags else {
                return None;
            };
            let parsed = LiteralParser::new(
                allocator,
                <&str>::from(slice(source, pattern)),
                Some(<&str>::from(slice(source, bare))),
                Options {
                    pattern_span_offset: pattern.start,
                    flags_span_offset: bare.start,
                },
            )
            .parse();
            (PatternReach::Read, parsed)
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

/// Writes a parsed pattern's elements into the numbered file tree as an embedded segment under the carrier.
struct PatternTreeWriter<'b, 't> {
    /// The file tree writer being written.
    builder: &'b mut FileTreeWriter<'t>,
}

impl<'a> Visit<'a> for PatternTreeWriter<'_, '_> {
    fn enter_node(&mut self, kind: RegExpAstKind<'a>) {
        let Some(node) = pattern_node(kind) else {
            return;
        };
        self.builder.enter_node(
            kind_bits(Kind::Pattern(node)),
            FieldCode::from(0_u16),
            Offset::from(kind.span().start),
        );
        let number = if let RegExpAstKind::Character(character) = kind {
            Some(character.value)
        } else if let RegExpAstKind::IndexedReference(reference) = kind {
            Some(reference.index)
        } else {
            None
        };
        if let Some(number) = number {
            let _written = self
                .builder
                .node_property_fmt(PATTERN_VALUE, format_args!("{number}"));
        }
    }

    fn leave_node(&mut self, kind: RegExpAstKind<'a>) {
        if pattern_node(kind).is_some() {
            self.builder.leave_node(Offset::from(kind.span().end));
        }
    }
}

/// Writes the pattern of every carrier into `builder` as an embedded segment and appends its facts to `out`.
pub(in super::super) fn written_numbered_patterns(
    allocator: &Allocator,
    source: NameText<'_>,
    carriers: &[Carrier],
    text_pool: &TextPool,
    builder: &mut FileTreeWriter<'_>,
    out: &mut Vec<CarrierFacts>,
) {
    for carrier in carriers {
        let Hosting::At(host) = carrier.host else {
            continue;
        };
        let Some(read) = parsed(allocator, source, carrier, text_pool) else {
            continue;
        };
        if read.reach == PatternReach::Checked && matches!(read.outcome, PatternOutcome::Parsed(_))
        {
            continue;
        }
        let mut fact = CarrierFacts {
            host,
            flags: PatternFlagText(<&str>::from(read.flags).to_owned()),
            refusal: None,
            flag_status: PatternFlagStatus::Accepted,
            place: None,
        };
        let text = EmbeddedText {
            text: source,
            mapping: EmbeddedMapping::Exact(Offset::from(0_u32)),
        };
        let _root = builder.embed(host, text);
        match &read.outcome {
            PatternOutcome::Parsed(pattern) => {
                PatternTreeWriter { builder }.visit_pattern(pattern);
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
        out.push(fact);
    }
}

/// The parser of the pattern string a call of `RegExp` is given at `pattern`, or of an empty one when it is given none.
fn constructor_parser<'a>(
    allocator: &'a Allocator,
    source: NameText<'a>,
    pattern: Option<Span>,
    flags: &PatternFlags,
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
