//! Lazy regular-expression carrier detection, shadowed-`RegExp` protection, and pattern parsing.

use super::super::constants::{
    EMPTY, EMPTY_PATTERN, GLOBAL, GLOBAL_THIS, HEX_ESCAPE, REGEX_DELIMITER, REGEXP_CONSTRUCTOR,
    UNICODE_ESCAPE, WINDOW,
};
use super::super::schemas;
use super::super::types::{
    CachedPattern, OwnedFlags, OxcFactMiss, OxcPatternBody, OxcPatternCarrier, OxcPatternInput,
    PatternItems, SourceText,
};
use super::semantics;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{Argument, Expression};
use oxc_regular_expression::ast::{
    Alternative, Character, CharacterClassContents, CharacterKind, Disjunction,
    LookAroundAssertionKind as Assertion, Pattern, Term,
};
use oxc_regular_expression::visit::RegExpAstKind;
use oxc_regular_expression::{ConstructorParser, LiteralParser, Options};
use oxc_semantic::Semantic;
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, PatternClass, PatternReference, PatternSequence, PatternStatus, SyntaxItem,
    SyntaxItemKey, SyntaxValue,
};
use ryo_language::{Flag, SyntaxProperty};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory as _};

/// Collect all parsed regular-expression AST nodes in preorder without a visitor trait impl.
fn collect_pattern_nodes<'a>(pattern: &'a Pattern<'a>, out: &mut Vec<RegExpAstKind<'a>>) {
    out.push(RegExpAstKind::Pattern(pattern));
    collect_disjunction_nodes(&pattern.body, out);
}

/// Collect nodes inside a regex disjunction.
fn collect_disjunction_nodes<'a>(disj: &'a Disjunction<'a>, out: &mut Vec<RegExpAstKind<'a>>) {
    out.push(RegExpAstKind::Disjunction(disj));
    for alt in &disj.body {
        collect_alternative_nodes(alt, out);
    }
}

/// Collect nodes inside a regex alternative.
fn collect_alternative_nodes<'a>(alt: &'a Alternative<'a>, out: &mut Vec<RegExpAstKind<'a>>) {
    out.push(RegExpAstKind::Alternative(alt));
    for term in &alt.body {
        collect_term_nodes(term, out);
    }
}

/// Collect nodes inside a regex term.
fn collect_term_nodes<'a>(term: &'a Term<'a>, out: &mut Vec<RegExpAstKind<'a>>) {
    match term {
        Term::BoundaryAssertion(it) => out.push(RegExpAstKind::BoundaryAssertion(it)),
        Term::LookAroundAssertion(it) => {
            out.push(RegExpAstKind::LookAroundAssertion(it));
            collect_disjunction_nodes(&it.body, out);
        }
        Term::Quantifier(it) => {
            out.push(RegExpAstKind::Quantifier(it));
            collect_term_nodes(&it.body, out);
        }
        Term::Character(it) => out.push(RegExpAstKind::Character(it)),
        Term::Dot(it) => out.push(RegExpAstKind::Dot(it)),
        Term::CharacterClassEscape(it) => out.push(RegExpAstKind::CharacterClassEscape(it)),
        Term::UnicodePropertyEscape(it) => out.push(RegExpAstKind::UnicodePropertyEscape(it)),
        Term::CharacterClass(it) => {
            out.push(RegExpAstKind::CharacterClass(it));
            for entry in &it.body {
                collect_class_contents(entry, out);
            }
        }
        Term::CapturingGroup(it) => {
            out.push(RegExpAstKind::CapturingGroup(it));
            collect_disjunction_nodes(&it.body, out);
        }
        Term::IgnoreGroup(it) => {
            out.push(RegExpAstKind::IgnoreGroup(it));
            collect_disjunction_nodes(&it.body, out);
        }
        Term::IndexedReference(it) => out.push(RegExpAstKind::IndexedReference(it)),
        Term::NamedReference(it) => out.push(RegExpAstKind::NamedReference(it)),
    }
}

/// Collect nodes inside a regex character class.
fn collect_class_contents<'a>(
    entry: &'a CharacterClassContents<'a>,
    out: &mut Vec<RegExpAstKind<'a>>,
) {
    match entry {
        CharacterClassContents::CharacterClassRange(it) => {
            out.push(RegExpAstKind::CharacterClassRange(it));
            out.push(RegExpAstKind::Character(&it.min));
            out.push(RegExpAstKind::Character(&it.max));
        }
        CharacterClassContents::CharacterClassEscape(it) => {
            out.push(RegExpAstKind::CharacterClassEscape(it));
        }
        CharacterClassContents::UnicodePropertyEscape(it) => {
            out.push(RegExpAstKind::UnicodePropertyEscape(it));
        }
        CharacterClassContents::Character(it) => out.push(RegExpAstKind::Character(it)),
        CharacterClassContents::NestedCharacterClass(it) => {
            out.push(RegExpAstKind::CharacterClass(it));
            for nested in &it.body {
                collect_class_contents(nested, out);
            }
        }
        CharacterClassContents::ClassStringDisjunction(it) => {
            for item in &it.body {
                for ch in &item.body {
                    out.push(RegExpAstKind::Character(ch));
                }
            }
        }
    }
}

/// Extract regex literal body/flags without allocations.
pub(in super::super) fn literal_pattern_input(
    source: SourceText<'_>,
    span: Span,
) -> Result<OxcPatternInput<'_>, OxcFactMiss> {
    let (body, flags) = span
        .source_text(source.0)
        .strip_prefix(REGEX_DELIMITER)
        .ok_or(OxcFactMiss::Pattern)?
        .rsplit_once(REGEX_DELIMITER)
        .ok_or(OxcFactMiss::Pattern)?;
    let Ok(size) = u32::try_from(flags.len()) else {
        return Err(OxcFactMiss::Pattern);
    };
    Ok(OxcPatternInput {
        body: SourceText(body),
        flags: SourceText(flags),
        carrier: OxcPatternCarrier::Literal,
        body_kind: OxcPatternBody::Static,
        options: Options {
            pattern_span_offset: span.start + 1,
            flags_span_offset: span.end - size,
        },
    })
}

/// Extract `RegExp(...)` constructor carrier while respecting lexical shadowing of both `RegExp`
/// and global receiver objects (`globalThis`, `global`, `window`).
pub(in super::super) fn constructor_pattern_input<'a>(
    semantic: &Semantic<'a>,
    kind: AstKind<'a>,
) -> Result<OxcPatternInput<'a>, OxcFactMiss> {
    let source = semantic.source_text();
    if let AstKind::RegExpLiteral(lit) = kind {
        return literal_pattern_input(SourceText(source), lit.span);
    }
    let (callee, args) = if let AstKind::CallExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else if let AstKind::NewExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else {
        return Err(OxcFactMiss::Pattern);
    };
    let is_regexp = if let Expression::Identifier(ident) = callee {
        ident.name == REGEXP_CONSTRUCTOR
    } else {
        callee.as_member_expression().is_some_and(|member| {
            member.static_property_name() == Some(REGEXP_CONSTRUCTOR)
                && matches!(
                    member.object(),
                    Expression::Identifier(ident)
                        if matches!(ident.name.as_str(), GLOBAL_THIS | GLOBAL | WINDOW)
                            && semantics::is_unbound_ident(semantic, ident) == Flag::Raised
                )
        })
    };
    if !is_regexp {
        return Err(OxcFactMiss::Pattern);
    }
    let resolve = |arg: &'a Argument<'a>| {
        let expr = arg
            .as_expression()
            .ok_or(OxcFactMiss::Pattern)?
            .without_parentheses();
        semantics::resolve_target(semantic, AstKind::from_expression(expr))
            .map(|resolved| resolved.target)
    };
    let first_resolved = args.first().map(resolve);
    let body = match first_resolved {
        Some(Ok(dest)) if semantics::decoded_string(dest).is_ok() => Some(dest),
        Some(Ok(_) | Err(_)) | None => None,
    };
    let is_regex_arg = matches!(first_resolved, Some(Ok(AstKind::RegExpLiteral(_))));
    let flags = match args.get(1) {
        Some(arg) => Some(resolve(arg)?),
        None => None,
    };
    let body_kind = if body.is_some() || args.is_empty() {
        OxcPatternBody::Static
    } else {
        OxcPatternBody::Dynamic
    };
    if body_kind == OxcPatternBody::Dynamic && flags.is_none() && !is_regex_arg {
        return Err(OxcFactMiss::Pattern);
    }
    Ok(OxcPatternInput {
        body: SourceText(body.map_or(EMPTY_PATTERN, |dest| dest.span().source_text(source))),
        flags: match flags {
            Some(dest) => semantics::decoded_string(dest)?,
            None => SourceText(EMPTY),
        },
        carrier: match flags {
            Some(dest) => OxcPatternCarrier::WithFlags(SourceText(dest.span().source_text(source))),
            None => OxcPatternCarrier::Constructor,
        },
        body_kind,
        options: Options {
            pattern_span_offset: body.map_or(0, |dest| dest.span().start),
            flags_span_offset: flags.map_or(0, |dest| dest.span().start),
        },
    })
}

/// Project one requested column from a `CachedPattern`.
pub(in super::super) fn project_cached_pattern(
    cached: &CachedPattern,
    property: SyntaxProperty,
) -> SyntaxValue {
    if property == SyntaxProperty::PatternStatus {
        if cached.body_kind == OxcPatternBody::Static
            || cached.status == PatternStatus::MalformedFlags
        {
            SyntaxValue::PatternStatus(cached.status)
        } else {
            SyntaxValue::Absent
        }
    } else if property == SyntaxProperty::PatternFlags {
        SyntaxValue::Text(cached.flags.0.as_str().into())
    } else if property == SyntaxProperty::PatternCharacter {
        SyntaxValue::Items(cached.characters.clone())
    } else if property == SyntaxProperty::PatternClass {
        SyntaxValue::Items(cached.classes.clone())
    } else if property == SyntaxProperty::PatternReference {
        SyntaxValue::Items(cached.references.clone())
    } else if property == SyntaxProperty::PatternSequence {
        SyntaxValue::Items(cached.sequences.clone())
    } else if property == SyntaxProperty::PatternIssue {
        SyntaxValue::Items(cached.issues.clone())
    } else {
        SyntaxValue::Absent
    }
}

/// Map a regex child span relative to its owning carrier node.
fn rel_item(owner: Span, span: Span, key: SyntaxItemKey) -> SyntaxItem {
    let rel = if owner.contains_inclusive(span) {
        Span::new(span.start - owner.start, span.end - owner.start)
    } else {
        Span::new(0, owner.size())
    };
    SyntaxItem {
        span: schemas::byte_span(rel),
        key,
    }
}

/// Parse one regex carrier once and cache all projected pattern columns.
pub(in super::super) fn parse_pattern(
    arena: &Allocator,
    source: SourceText<'_>,
    owner: Span,
    input: &OxcPatternInput<'_>,
) -> CachedPattern {
    let quoted = match input.carrier {
        OxcPatternCarrier::WithFlags(raw) => Some(raw.0),
        OxcPatternCarrier::Literal | OxcPatternCarrier::Constructor => None,
    };
    let parsed = match input.carrier {
        OxcPatternCarrier::Literal => {
            LiteralParser::new(arena, input.body.0, Some(input.flags.0), input.options).parse()
        }
        OxcPatternCarrier::Constructor | OxcPatternCarrier::WithFlags(_) => {
            ConstructorParser::new(arena, input.body.0, quoted, input.options).parse()
        }
    };
    let mut leaves = Vec::new();
    let mut issues = Vec::new();
    let status = match &parsed {
        Ok(pattern) => {
            collect_pattern_nodes(pattern, &mut leaves);
            PatternStatus::Valid
        }
        Err(error) => {
            let mut status_out = PatternStatus::Malformed;
            if let Some(label) = error.labels.as_slice().first() {
                let start = label.offset();
                if quoted.is_some_and(|raw| {
                    start >= input.options.flags_span_offset
                        && usize::try_from(start - input.options.flags_span_offset)
                            .is_ok_and(|offset| offset < raw.len())
                }) {
                    status_out = PatternStatus::MalformedFlags;
                }
                issues.push(rel_item(
                    owner,
                    Span::new(
                        start,
                        if status_out == PatternStatus::MalformedFlags {
                            start
                        } else {
                            start + label.len()
                        },
                    ),
                    SyntaxItemKey::PatternIssue(status_out),
                ));
            }
            status_out
        }
    };
    let items = if input.body_kind == OxcPatternBody::Dynamic {
        PatternItems {
            characters: Vec::new(),
            classes: Vec::new(),
            references: Vec::new(),
            sequences: Vec::new(),
        }
    } else {
        collect_pattern_items(source, owner, &leaves)
    };
    CachedPattern {
        body_kind: input.body_kind,
        status,
        flags: OwnedFlags(input.flags.0.to_owned()),
        characters: items.characters.into_boxed_slice(),
        classes: items.classes.into_boxed_slice(),
        references: items.references.into_boxed_slice(),
        sequences: items.sequences.into_boxed_slice(),
        issues: issues.into_boxed_slice(),
    }
}

/// Collect regex character, class, backreference, and sequence items from parsed nodes.
fn collect_pattern_items(
    source: SourceText<'_>,
    owner: Span,
    nodes: &[RegExpAstKind<'_>],
) -> PatternItems {
    let mut characters = Vec::new();
    let mut classes = Vec::new();
    let mut references = Vec::new();
    let mut sequences = Vec::new();
    let mut groups: Vec<(u32, Option<&str>, Span)> = Vec::new();
    let mut next_group = 0_u32;
    for node in nodes {
        if let RegExpAstKind::CapturingGroup(group) = node {
            next_group += 1;
            groups.push((next_group, group.name.as_deref(), group.span));
        }
    }
    for node in nodes {
        if let RegExpAstKind::Character(ch) = node {
            characters.push(rel_item(owner, ch.span, char_key(ch, source)));
        } else if let RegExpAstKind::CharacterClass(cls) = node {
            let class_kind = if cls.negative {
                PatternClass::Negated
            } else if cls.body.is_empty() {
                PatternClass::Empty
            } else {
                PatternClass::Populated
            };
            classes.push(rel_item(
                owner,
                cls.span,
                SyntaxItemKey::PatternClass(class_kind),
            ));
            collect_sequences(&cls.body, owner, &mut sequences);
        } else if let RegExpAstKind::IndexedReference(ref_node) = node {
            let target = groups
                .iter()
                .find(|(idx, _, _)| *idx == ref_node.index)
                .map(|(_, _, span)| *span);
            if let Some(group_span) = target {
                references.push(rel_item(
                    owner,
                    ref_node.span,
                    SyntaxItemKey::PatternReference(ref_relation(nodes, group_span, ref_node.span)),
                ));
            }
        } else if let RegExpAstKind::NamedReference(ref_node) = node {
            for (_, name, group_span) in &groups {
                if *name == Some(ref_node.name.as_str()) {
                    references.push(rel_item(
                        owner,
                        ref_node.span,
                        SyntaxItemKey::PatternReference(ref_relation(
                            nodes,
                            *group_span,
                            ref_node.span,
                        )),
                    ));
                }
            }
        } else {
            // Other regex AST nodes do not emit character/class/reference items.
        }
    }
    PatternItems {
        characters,
        classes,
        references,
        sequences,
    }
}

/// Classify a parsed regex character escape form.
fn char_key(character: &Character, source: SourceText<'_>) -> SyntaxItemKey {
    let raw = character.span.source_text(source.0);
    let escape = match character.kind {
        CharacterKind::HexadecimalEscape => CharacterEscape::Hex,
        CharacterKind::UnicodeEscape => CharacterEscape::Unicode,
        CharacterKind::Null => CharacterEscape::Octal(1),
        CharacterKind::Octal1 | CharacterKind::Octal2 | CharacterKind::Octal3 => {
            CharacterEscape::Octal(raw.chars().rev().take_while(|ch| ch.is_digit(8)).count())
        }
        CharacterKind::ControlLetter | CharacterKind::SingleEscape => CharacterEscape::Control,
        CharacterKind::Identifier | CharacterKind::Symbol => {
            if raw.starts_with(HEX_ESCAPE) {
                CharacterEscape::Hex
            } else if raw.starts_with(UNICODE_ESCAPE) {
                CharacterEscape::Unicode
            } else {
                CharacterEscape::Literal
            }
        }
    };
    SyntaxItemKey::PatternCharacter {
        code_point: character.value,
        escape,
    }
}

/// Classify contiguous multi-codepoint sequences inside a regex character class.
fn collect_sequences(body: &[CharacterClassContents<'_>], owner: Span, out: &mut Vec<SyntaxItem>) {
    let is_mark = |ch: &Character| {
        char::from_u32(ch.value)
            .is_some_and(|ch_val| ch_val.general_category_group() == GeneralCategoryGroup::Mark)
    };
    let mut prev: Option<&Character> = None;
    let mut prefix: Option<u32> = None;
    for part in body {
        let CharacterClassContents::Character(next) = part else {
            prev = None;
            prefix = None;
            continue;
        };
        if let Some(left) = prev {
            let cat = match (left.value, next.value) {
                (0xd800..=0xdbff, 0xdc00..=0xdfff) => Some(PatternSequence::SurrogatePair),
                (0x1f1e6..=0x1f1ff, 0x1f1e6..=0x1f1ff) => Some(PatternSequence::RegionalIndicator),
                (_, 0x1f3fb..=0x1f3ff) => Some(PatternSequence::EmojiModifier),
                _ if !is_mark(left) && is_mark(next) => Some(PatternSequence::CombiningMark),
                _ => None,
            };
            if let Some(seq) = cat {
                out.push(rel_item(
                    owner,
                    Span::new(left.span.start, next.span.end),
                    SyntaxItemKey::PatternSequence(seq),
                ));
            }
            if left.value == 0x200d
                && let Some(start) = prefix
            {
                out.push(rel_item(
                    owner,
                    Span::new(start, next.span.end),
                    SyntaxItemKey::PatternSequence(PatternSequence::JoinedCluster),
                ));
            }
            prefix = Some(left.span.start);
        }
        prev = Some(next);
    }
}

/// Determine backreference relation (nested, disjunctive, negated, backward, forward, preceding).
fn ref_relation(nodes: &[RegExpAstKind<'_>], group: Span, reference: Span) -> PatternReference {
    if group.contains_inclusive(reference) {
        return PatternReference::Nested;
    }
    let mut reverse = false;
    for node in nodes {
        if let RegExpAstKind::Disjunction(disj) = node
            && disj.body.len() > 1
            && disj.span.contains_inclusive(reference)
            && disj.span.contains_inclusive(group)
            && !disj.body.iter().any(|alt| {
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
            } else if matches!(
                assertion.kind,
                Assertion::NegativeLookbehind | Assertion::NegativeLookahead
            ) {
                return PatternReference::Negated;
            } else {
                // Positive lookaround outside reference does not negate the capture.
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
