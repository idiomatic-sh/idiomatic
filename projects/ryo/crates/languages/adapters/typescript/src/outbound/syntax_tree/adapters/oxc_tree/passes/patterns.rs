//! Lazy regular-expression carrier detection, shadowed-`RegExp` protection, and pattern parsing.

use super::super::constants::{
    EMPTY, EMPTY_PATTERN, GLOBAL, GLOBAL_THIS, HEX_ESCAPE, REGEX_DELIMITER, REGEXP_CONSTRUCTOR,
    UNICODE_ESCAPE, WINDOW,
};
use super::super::schemas;
use super::super::types::{
    CachedItem, CachedPattern, OwnedFlags, OxcFactMiss, OxcPatternBody, OxcPatternCarrier,
    OxcPatternInput, ResolveCtx, SourceText,
};
use super::{semantics, semantics_locate};
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{Argument, Expression};
use oxc_regular_expression::ast::{
    Alternative, Character, CharacterClassContents, CharacterKind, ClassString, Disjunction,
    LookAroundAssertionKind as Assertion, Pattern, Term,
};
use oxc_regular_expression::visit::RegExpAstKind;
use oxc_regular_expression::{ConstructorParser, LiteralParser, Options};
use oxc_span::{GetSpan as _, Span};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, PatternClass, PatternReference, PatternSequence, PatternStatus, SyntaxItem,
    SyntaxItemKey, SyntaxValue,
};
use ryo_language::{Flag, SyntaxProperty};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory as _};

/// Explicit stack frame for iterative preorder regular-expression AST collection.
enum RegexWalk<'a> {
    /// Collect a regex disjunction and its alternatives.
    Disjunction(&'a Disjunction<'a>),
    /// Collect remaining alternatives left-to-right.
    Alternatives(&'a [Alternative<'a>]),
    /// Collect remaining terms left-to-right.
    Terms(&'a [Term<'a>]),
    /// Collect one regex term and its children.
    Term(&'a Term<'a>),
    /// Collect remaining character-class entries left-to-right.
    ClassContents(&'a [CharacterClassContents<'a>]),
    /// Collect remaining class-string disjunction items left-to-right.
    ClassStrings(&'a [ClassString<'a>]),
    /// Collect remaining characters inside a class string left-to-right.
    Chars(&'a [Character]),
}

/// Emit one regex `Term` and schedule its child subtrees on `stack`.
fn push_regex_term<'a>(
    term: &'a Term<'a>,
    out: &mut Vec<RegExpAstKind<'a>>,
    stack: &mut Vec<RegexWalk<'a>>,
) {
    match term {
        Term::BoundaryAssertion(it) => out.push(RegExpAstKind::BoundaryAssertion(it)),
        Term::LookAroundAssertion(it) => {
            out.push(RegExpAstKind::LookAroundAssertion(it));
            stack.push(RegexWalk::Disjunction(&it.body));
        }
        Term::Quantifier(it) => {
            out.push(RegExpAstKind::Quantifier(it));
            stack.push(RegexWalk::Term(&it.body));
        }
        Term::Character(it) => out.push(RegExpAstKind::Character(it)),
        Term::Dot(it) => out.push(RegExpAstKind::Dot(it)),
        Term::CharacterClassEscape(it) => out.push(RegExpAstKind::CharacterClassEscape(it)),
        Term::UnicodePropertyEscape(it) => out.push(RegExpAstKind::UnicodePropertyEscape(it)),
        Term::CharacterClass(it) => {
            out.push(RegExpAstKind::CharacterClass(it));
            if !it.body.is_empty() {
                stack.push(RegexWalk::ClassContents(&it.body));
            }
        }
        Term::CapturingGroup(it) => {
            out.push(RegExpAstKind::CapturingGroup(it));
            stack.push(RegexWalk::Disjunction(&it.body));
        }
        Term::IgnoreGroup(it) => {
            out.push(RegExpAstKind::IgnoreGroup(it));
            stack.push(RegexWalk::Disjunction(&it.body));
        }
        Term::IndexedReference(it) => out.push(RegExpAstKind::IndexedReference(it)),
        Term::NamedReference(it) => out.push(RegExpAstKind::NamedReference(it)),
    }
}

/// Emit one regex `CharacterClassContents` entry and schedule nested entries on `stack`.
fn push_regex_class_entry<'a>(
    entry: &'a CharacterClassContents<'a>,
    out: &mut Vec<RegExpAstKind<'a>>,
    stack: &mut Vec<RegexWalk<'a>>,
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
            if !it.body.is_empty() {
                stack.push(RegexWalk::ClassContents(&it.body));
            }
        }
        CharacterClassContents::ClassStringDisjunction(it) => {
            if !it.body.is_empty() {
                stack.push(RegexWalk::ClassStrings(&it.body));
            }
        }
    }
}

/// Collect all parsed regular-expression AST nodes iteratively in preorder.
fn collect_pattern_nodes<'a>(pattern: &'a Pattern<'a>, out: &mut Vec<RegExpAstKind<'a>>) {
    out.push(RegExpAstKind::Pattern(pattern));
    let mut stack = Vec::with_capacity(16);
    stack.push(RegexWalk::Disjunction(&pattern.body));
    while let Some(task) = stack.pop() {
        match task {
            RegexWalk::Disjunction(disj) => {
                out.push(RegExpAstKind::Disjunction(disj));
                if !disj.body.is_empty() {
                    stack.push(RegexWalk::Alternatives(&disj.body));
                }
            }
            RegexWalk::Alternatives(alts) => {
                if let Some((first, rest)) = alts.split_first() {
                    if !rest.is_empty() {
                        stack.push(RegexWalk::Alternatives(rest));
                    }
                    out.push(RegExpAstKind::Alternative(first));
                    if !first.body.is_empty() {
                        stack.push(RegexWalk::Terms(&first.body));
                    }
                }
            }
            RegexWalk::Terms(terms) => {
                if let Some((first, rest)) = terms.split_first() {
                    if !rest.is_empty() {
                        stack.push(RegexWalk::Terms(rest));
                    }
                    stack.push(RegexWalk::Term(first));
                }
            }
            RegexWalk::Term(term) => push_regex_term(term, out, &mut stack),
            RegexWalk::ClassContents(entries) => {
                if let Some((first, rest)) = entries.split_first() {
                    if !rest.is_empty() {
                        stack.push(RegexWalk::ClassContents(rest));
                    }
                    push_regex_class_entry(first, out, &mut stack);
                }
            }
            RegexWalk::ClassStrings(items) => {
                if let Some((first, rest)) = items.split_first() {
                    if !rest.is_empty() {
                        stack.push(RegexWalk::ClassStrings(rest));
                    }
                    if !first.body.is_empty() {
                        stack.push(RegexWalk::Chars(&first.body));
                    }
                }
            }
            RegexWalk::Chars(chars) => {
                if let Some((first, rest)) = chars.split_first() {
                    out.push(RegExpAstKind::Character(first));
                    if !rest.is_empty() {
                        stack.push(RegexWalk::Chars(rest));
                    }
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
    ctx: ResolveCtx<'_, 'a>,
    source: SourceText<'a>,
    kind: AstKind<'a>,
    cache: &mut semantics_locate::LocateCache<'a>,
) -> Result<OxcPatternInput<'a>, OxcFactMiss> {
    if let AstKind::RegExpLiteral(lit) = kind {
        return literal_pattern_input(source, lit.span);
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
                            && semantics::is_unbound_ident(ctx.scopes, ident) == Flag::Raised
                )
        })
    };
    if !is_regexp {
        return Err(OxcFactMiss::Pattern);
    }
    let mut resolve = |arg: &'a Argument<'a>| {
        let expr = arg
            .as_expression()
            .ok_or(OxcFactMiss::Pattern)?
            .without_parentheses();
        semantics_locate::resolve_target_from_scoping(ctx, AstKind::from_expression(expr), cache)
            .map(|resolved| resolved.target)
    };
    let first_resolved = args.first().map(&mut resolve);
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
        body: SourceText(body.map_or(EMPTY_PATTERN, |dest| dest.span().source_text(source.0))),
        flags: match flags {
            Some(dest) => semantics::decoded_string(dest)?,
            None => SourceText(EMPTY),
        },
        carrier: match flags {
            Some(dest) => {
                OxcPatternCarrier::WithFlags(SourceText(dest.span().source_text(source.0)))
            }
            None => OxcPatternCarrier::Constructor,
        },
        body_kind,
        options: Options {
            pattern_span_offset: body.map_or(0, |dest| dest.span().start),
            flags_span_offset: flags.map_or(0, |dest| dest.span().start),
        },
    })
}

/// Collected regex pattern AST items before freezing into `CachedPattern`.
struct PatternItems {
    /// Parsed character items.
    characters: Vec<CachedItem<(CharacterEscape, u32)>>,
    /// Parsed character-class items.
    classes: Vec<CachedItem<PatternClass>>,
    /// Parsed backreference items.
    references: Vec<CachedItem<PatternReference>>,
    /// Parsed character-sequence items.
    sequences: Vec<CachedItem<PatternSequence>>,
}

/// Materialize one slice of compact `Copy` cached items into `SyntaxValue::Items`.
fn materialize_items<K>(items: &[CachedItem<K>], to_key: fn(K) -> SyntaxItemKey) -> SyntaxValue
where
    K: Copy,
{
    SyntaxValue::Items(
        items
            .iter()
            .map(|item| SyntaxItem {
                span: item.span,
                key: to_key(item.key),
            })
            .collect(),
    )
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
        materialize_items(&cached.characters, |(escape, code_point)| {
            SyntaxItemKey::PatternCharacter { escape, code_point }
        })
    } else if property == SyntaxProperty::PatternClass {
        materialize_items(&cached.classes, SyntaxItemKey::PatternClass)
    } else if property == SyntaxProperty::PatternReference {
        materialize_items(&cached.references, SyntaxItemKey::PatternReference)
    } else if property == SyntaxProperty::PatternSequence {
        materialize_items(&cached.sequences, SyntaxItemKey::PatternSequence)
    } else if property == SyntaxProperty::PatternIssue {
        materialize_items(&cached.issues, SyntaxItemKey::PatternIssue)
    } else {
        SyntaxValue::Absent
    }
}

/// Map a regex child span relative to its owning carrier node.
fn rel_item<K>(owner: Span, span: Span, key: K) -> CachedItem<K> {
    let rel = if owner.contains_inclusive(span) {
        Span::new(span.start - owner.start, span.end - owner.start)
    } else {
        Span::new(0, owner.size())
    };
    CachedItem {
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
                    status_out,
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

/// Head and tail indices into the flat named-capture span chain.
#[derive(Clone, Copy)]
struct NamedGroupChain {
    /// First entry index for this group name.
    head: usize,
    /// Last entry index for this group name.
    tail: usize,
}

/// One node in the flat singly-linked chain of duplicate named capture spans.
#[derive(Clone, Copy)]
struct NamedGroupNode {
    /// Byte span of the capturing group.
    span: Span,
    /// Next entry index (`usize::MAX` terminates the chain).
    next: usize,
}

/// Deferred backreference resolved in a single flat pass preserving AST order.
#[derive(Clone, Copy)]
enum PendingRef {
    /// Positional backreference resolved directly to one group span.
    Single {
        /// Span of the referenced capturing group.
        group: Span,
        /// Span of the backreference node.
        reference: Span,
    },
    /// Named backreference linked to the head of its flat group-span chain.
    Chain {
        /// Head index in `named_chain`.
        head: usize,
        /// Span of the backreference node.
        reference: Span,
    },
}

/// Resolve deferred positional and named backreferences in a single flat pass preserving order.
fn resolve_pending_refs(
    owner: Span,
    nodes: &[RegExpAstKind<'_>],
    named_chain: &[NamedGroupNode],
    pending_refs: &[PendingRef],
    references: &mut Vec<CachedItem<PatternReference>>,
) {
    let mut ref_idx = 0_usize;
    let mut chain_cur = usize::MAX;
    while let Some(item) = pending_refs.get(ref_idx) {
        match *item {
            PendingRef::Single { group, reference } => {
                references.push(rel_item(
                    owner,
                    reference,
                    ref_relation(nodes, group, reference),
                ));
                ref_idx += 1;
            }
            PendingRef::Chain { head, reference } => {
                let cur = if chain_cur == usize::MAX {
                    head
                } else {
                    chain_cur
                };
                if let Some(&entry) = named_chain.get(cur) {
                    references.push(rel_item(
                        owner,
                        reference,
                        ref_relation(nodes, entry.span, reference),
                    ));
                    if entry.next == usize::MAX {
                        chain_cur = usize::MAX;
                        ref_idx += 1;
                    } else {
                        chain_cur = entry.next;
                    }
                } else {
                    chain_cur = usize::MAX;
                    ref_idx += 1;
                }
            }
        }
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
    let mut group_spans: Vec<Span> = Vec::new();
    let mut named_heads: FxHashMap<&str, NamedGroupChain> = FxHashMap::default();
    let mut named_chain: Vec<NamedGroupNode> = Vec::new();
    for node in nodes {
        if let RegExpAstKind::CapturingGroup(group) = node {
            group_spans.push(group.span);
            if let Some(label) = group.name.as_deref() {
                let entry_idx = named_chain.len();
                named_chain.push(NamedGroupNode {
                    span: group.span,
                    next: usize::MAX,
                });
                if let Some(chain) = named_heads.get_mut(label) {
                    if let Some(prev) = named_chain.get_mut(chain.tail) {
                        prev.next = entry_idx;
                    }
                    chain.tail = entry_idx;
                } else {
                    named_heads.extend([(
                        label,
                        NamedGroupChain {
                            head: entry_idx,
                            tail: entry_idx,
                        },
                    )]);
                }
            }
        }
    }
    let mut pending_refs: Vec<PendingRef> = Vec::new();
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
            classes.push(rel_item(owner, cls.span, class_kind));
            collect_sequences(&cls.body, owner, &mut sequences);
        } else if let RegExpAstKind::IndexedReference(ref_node) = node {
            if let Ok(one_based) = usize::try_from(ref_node.index)
                && let Some(idx) = one_based.checked_sub(1)
                && let Some(&group_span) = group_spans.get(idx)
            {
                pending_refs.push(PendingRef::Single {
                    group: group_span,
                    reference: ref_node.span,
                });
            }
        } else if let RegExpAstKind::NamedReference(ref_node) = node {
            if let Some(chain) = named_heads.get(ref_node.name.as_str()) {
                pending_refs.push(PendingRef::Chain {
                    head: chain.head,
                    reference: ref_node.span,
                });
            }
        } else {
            // Other regex AST nodes do not emit character/class/reference items.
        }
    }
    resolve_pending_refs(owner, nodes, &named_chain, &pending_refs, &mut references);
    PatternItems {
        characters,
        classes,
        references,
        sequences,
    }
}

/// Classify a parsed regex character escape form.
fn char_key(character: &Character, source: SourceText<'_>) -> (CharacterEscape, u32) {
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
    (escape, character.value)
}

/// Immediately preceding character inside a regex character-class sequence scan.
enum PrevChar<'a> {
    /// No contiguous preceding character.
    None,
    /// Immediately preceding character item.
    Char(&'a Character),
}

/// Start byte offset of the character preceding a ZWJ joiner inside a character class.
enum PrefixStart {
    /// No preceding prefix character start is active.
    None,
    /// Byte offset where the prefix character starts.
    At(u32),
}

/// Matched multi-codepoint sequence category between two adjacent class characters.
enum SeqMatch {
    /// Pair does not form a tracked multi-codepoint sequence.
    None,
    /// Pair forms a tracked multi-codepoint sequence.
    Matched(PatternSequence),
}

/// Classify contiguous multi-codepoint sequences inside a regex character class.
fn collect_sequences(
    body: &[CharacterClassContents<'_>],
    owner: Span,
    out: &mut Vec<CachedItem<PatternSequence>>,
) {
    let is_mark = |ch: &Character| {
        char::from_u32(ch.value)
            .is_some_and(|ch_val| ch_val.general_category_group() == GeneralCategoryGroup::Mark)
    };
    let mut prev = PrevChar::None;
    let mut prefix = PrefixStart::None;
    for part in body {
        let CharacterClassContents::Character(next) = part else {
            prev = PrevChar::None;
            prefix = PrefixStart::None;
            continue;
        };
        if let PrevChar::Char(left) = prev {
            let cat = match (left.value, next.value) {
                (0xd800..=0xdbff, 0xdc00..=0xdfff) => {
                    SeqMatch::Matched(PatternSequence::SurrogatePair)
                }
                (0x1f1e6..=0x1f1ff, 0x1f1e6..=0x1f1ff) => {
                    SeqMatch::Matched(PatternSequence::RegionalIndicator)
                }
                (_, 0x1f3fb..=0x1f3ff) => SeqMatch::Matched(PatternSequence::EmojiModifier),
                _ if !is_mark(left) && is_mark(next) => {
                    SeqMatch::Matched(PatternSequence::CombiningMark)
                }
                _ => SeqMatch::None,
            };
            if let SeqMatch::Matched(seq) = cat {
                out.push(rel_item(
                    owner,
                    Span::new(left.span.start, next.span.end),
                    seq,
                ));
            }
            if left.value == 0x200d
                && let PrefixStart::At(start) = prefix
            {
                out.push(rel_item(
                    owner,
                    Span::new(start, next.span.end),
                    PatternSequence::JoinedCluster,
                ));
            }
            prefix = PrefixStart::At(left.span.start);
        }
        prev = PrevChar::Char(next);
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
        {
            let alt_idx = disj.body.partition_point(|alt| alt.span.end < group.start);
            if !disj.body.get(alt_idx).is_some_and(|alt| {
                alt.span.contains_inclusive(group) && alt.span.contains_inclusive(reference)
            }) {
                return PatternReference::Disjunctive;
            }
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
