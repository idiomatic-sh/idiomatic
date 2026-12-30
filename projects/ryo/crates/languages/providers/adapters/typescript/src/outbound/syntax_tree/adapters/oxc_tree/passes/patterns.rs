//! Lazy regular-expression carrier detection, shadowed-`RegExp` protection, and pattern parsing.

use super::super::constants::{HEX_ESCAPE, UNICODE_ESCAPE};
use super::super::schemas;
use super::super::types::{
    CachedItem, CachedPattern, CodePoint, OwnedFlags, OxcBytePos, OxcPatternBody,
    OxcPatternCarrier, OxcPatternInput, PatternCharEntry, SourceText,
};
use oxc_allocator::Allocator;
use oxc_regular_expression::ast::{
    Alternative, Character, CharacterClassContents, CharacterKind, ClassString, Disjunction,
    LookAroundAssertionKind as Assertion, Pattern, Term,
};
use oxc_regular_expression::visit::RegExpAstKind;
use oxc_regular_expression::{ConstructorParser, LiteralParser};
use oxc_span::Span;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, PatternClass, PatternReference, PatternSequence, PatternStatus, SyntaxItem,
    SyntaxItemKey, SyntaxValue,
};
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

/// Iterative preorder regular-expression AST node collector.
struct RegexNodeCollector<'a> {
    /// Flattened preorder regex AST nodes.
    out: Vec<RegExpAstKind<'a>>,
    /// Explicit iterative traversal stack.
    stack: Vec<RegexWalk<'a>>,
}

impl<'a> RegexNodeCollector<'a> {
    /// Emit one regex `Term` and schedule its child subtrees on `self.stack`.
    fn push_regex_term(&mut self, term: &'a Term<'a>) {
        match term {
            Term::BoundaryAssertion(it) => self.out.push(RegExpAstKind::BoundaryAssertion(it)),
            Term::LookAroundAssertion(it) => {
                self.out.push(RegExpAstKind::LookAroundAssertion(it));
                self.stack.push(RegexWalk::Disjunction(&it.body));
            }
            Term::Quantifier(it) => {
                self.out.push(RegExpAstKind::Quantifier(it));
                self.stack.push(RegexWalk::Term(&it.body));
            }
            Term::Character(it) => self.out.push(RegExpAstKind::Character(it)),
            Term::Dot(it) => self.out.push(RegExpAstKind::Dot(it)),
            Term::CharacterClassEscape(it) => {
                self.out.push(RegExpAstKind::CharacterClassEscape(it));
            }
            Term::UnicodePropertyEscape(it) => {
                self.out.push(RegExpAstKind::UnicodePropertyEscape(it));
            }
            Term::CharacterClass(it) => {
                self.out.push(RegExpAstKind::CharacterClass(it));
                if !it.body.is_empty() {
                    self.stack.push(RegexWalk::ClassContents(&it.body));
                }
            }
            Term::CapturingGroup(it) => {
                self.out.push(RegExpAstKind::CapturingGroup(it));
                self.stack.push(RegexWalk::Disjunction(&it.body));
            }
            Term::IgnoreGroup(it) => {
                self.out.push(RegExpAstKind::IgnoreGroup(it));
                self.stack.push(RegexWalk::Disjunction(&it.body));
            }
            Term::IndexedReference(it) => self.out.push(RegExpAstKind::IndexedReference(it)),
            Term::NamedReference(it) => self.out.push(RegExpAstKind::NamedReference(it)),
        }
    }

    /// Emit one regex `CharacterClassContents` entry and schedule nested entries on `self.stack`.
    fn push_regex_class_entry(&mut self, entry: &'a CharacterClassContents<'a>) {
        match entry {
            CharacterClassContents::CharacterClassRange(it) => {
                self.out.push(RegExpAstKind::CharacterClassRange(it));
                self.out.push(RegExpAstKind::Character(&it.min));
                self.out.push(RegExpAstKind::Character(&it.max));
            }
            CharacterClassContents::CharacterClassEscape(it) => {
                self.out.push(RegExpAstKind::CharacterClassEscape(it));
            }
            CharacterClassContents::UnicodePropertyEscape(it) => {
                self.out.push(RegExpAstKind::UnicodePropertyEscape(it));
            }
            CharacterClassContents::Character(it) => self.out.push(RegExpAstKind::Character(it)),
            CharacterClassContents::NestedCharacterClass(it) => {
                self.out.push(RegExpAstKind::CharacterClass(it));
                if !it.body.is_empty() {
                    self.stack.push(RegexWalk::ClassContents(&it.body));
                }
            }
            CharacterClassContents::ClassStringDisjunction(it) => {
                if !it.body.is_empty() {
                    self.stack.push(RegexWalk::ClassStrings(&it.body));
                }
            }
        }
    }

    /// Collect all parsed regular-expression AST nodes iteratively in preorder.
    pub(super) fn collect(pattern: &'a Pattern<'a>) -> Vec<RegExpAstKind<'a>> {
        let mut collector = Self {
            out: Vec::with_capacity(16),
            stack: Vec::with_capacity(16),
        };
        collector.out.push(RegExpAstKind::Pattern(pattern));
        collector.stack.push(RegexWalk::Disjunction(&pattern.body));
        while let Some(task) = collector.stack.pop() {
            match task {
                RegexWalk::Disjunction(disj) => {
                    collector.out.push(RegExpAstKind::Disjunction(disj));
                    if !disj.body.is_empty() {
                        collector.stack.push(RegexWalk::Alternatives(&disj.body));
                    }
                }
                RegexWalk::Alternatives(alts) => {
                    if let Some((first, rest)) = alts.split_first() {
                        if !rest.is_empty() {
                            collector.stack.push(RegexWalk::Alternatives(rest));
                        }
                        collector.out.push(RegExpAstKind::Alternative(first));
                        if !first.body.is_empty() {
                            collector.stack.push(RegexWalk::Terms(&first.body));
                        }
                    }
                }
                RegexWalk::Terms(terms) => {
                    if let Some((first, rest)) = terms.split_first() {
                        if !rest.is_empty() {
                            collector.stack.push(RegexWalk::Terms(rest));
                        }
                        collector.stack.push(RegexWalk::Term(first));
                    }
                }
                RegexWalk::Term(term) => collector.push_regex_term(term),
                RegexWalk::ClassContents(entries) => {
                    if let Some((first, rest)) = entries.split_first() {
                        if !rest.is_empty() {
                            collector.stack.push(RegexWalk::ClassContents(rest));
                        }
                        collector.push_regex_class_entry(first);
                    }
                }
                RegexWalk::ClassStrings(items) => {
                    if let Some((first, rest)) = items.split_first() {
                        if !rest.is_empty() {
                            collector.stack.push(RegexWalk::ClassStrings(rest));
                        }
                        if !first.body.is_empty() {
                            collector.stack.push(RegexWalk::Chars(&first.body));
                        }
                    }
                }
                RegexWalk::Chars(chars) => {
                    if let Some((first, rest)) = chars.split_first() {
                        collector.out.push(RegExpAstKind::Character(first));
                        if !rest.is_empty() {
                            collector.stack.push(RegexWalk::Chars(rest));
                        }
                    }
                }
            }
        }
        collector.out
    }
}

/// Dense index into the flat named-capture span chain (`usize::MAX` terminates).
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct GroupNodeIdx(usize);

/// Named capturing group label used as key in `named_heads`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
struct GroupLabel<'a>(&'a str);

/// Collected regex pattern AST items before freezing into `CachedPattern`.
struct PatternItems {
    /// Parsed character items.
    characters: Vec<CachedItem<PatternCharEntry>>,
    /// Parsed character-class items.
    classes: Vec<CachedItem<PatternClass>>,
    /// Parsed backreference items.
    references: Vec<CachedItem<PatternReference>>,
    /// Parsed character-sequence items.
    sequences: Vec<CachedItem<PatternSequence>>,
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
        SyntaxValue::Items(
            cached
                .characters
                .iter()
                .map(|item| SyntaxItem {
                    span: item.span,
                    key: SyntaxItemKey::PatternCharacter {
                        escape: item.key.escape,
                        code_point: item.key.code_point.0,
                    },
                })
                .collect(),
        )
    } else if property == SyntaxProperty::PatternClass {
        SyntaxValue::Items(
            cached
                .classes
                .iter()
                .map(|item| SyntaxItem {
                    span: item.span,
                    key: SyntaxItemKey::PatternClass(item.key),
                })
                .collect(),
        )
    } else if property == SyntaxProperty::PatternReference {
        SyntaxValue::Items(
            cached
                .references
                .iter()
                .map(|item| SyntaxItem {
                    span: item.span,
                    key: SyntaxItemKey::PatternReference(item.key),
                })
                .collect(),
        )
    } else if property == SyntaxProperty::PatternSequence {
        SyntaxValue::Items(
            cached
                .sequences
                .iter()
                .map(|item| SyntaxItem {
                    span: item.span,
                    key: SyntaxItemKey::PatternSequence(item.key),
                })
                .collect(),
        )
    } else if property == SyntaxProperty::PatternIssue {
        SyntaxValue::Items(
            cached
                .issues
                .iter()
                .map(|item| SyntaxItem {
                    span: item.span,
                    key: SyntaxItemKey::PatternIssue(item.key),
                })
                .collect(),
        )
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
            leaves = RegexNodeCollector::collect(pattern);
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
        PatternItems::collect(source, owner, &leaves)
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
    head: GroupNodeIdx,
    /// Last entry index for this group name.
    tail: GroupNodeIdx,
}

/// One node in the flat singly-linked chain of duplicate named capture spans.
#[derive(Clone, Copy)]
struct NamedGroupNode {
    /// Byte span of the capturing group.
    span: Span,
    /// Next entry index (`GroupNodeIdx(usize::MAX)` terminates the chain).
    next: GroupNodeIdx,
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
        head: GroupNodeIdx,
        /// Span of the backreference node.
        reference: Span,
    },
}

impl PatternItems {
    /// Resolve deferred positional and named backreferences in a single flat pass preserving order.
    fn resolve_pending_refs(
        &mut self,
        owner: Span,
        nodes: &[RegExpAstKind<'_>],
        named_chain: &[NamedGroupNode],
        pending_refs: &[PendingRef],
    ) {
        let mut ref_idx = 0_usize;
        let mut chain_cur = GroupNodeIdx(usize::MAX);
        while let Some(item) = pending_refs.get(ref_idx) {
            match *item {
                PendingRef::Single { group, reference } => {
                    self.references.push(rel_item(
                        owner,
                        reference,
                        ref_relation(nodes, group, reference),
                    ));
                    ref_idx += 1;
                }
                PendingRef::Chain { head, reference } => {
                    let cur = if chain_cur.0 == usize::MAX {
                        head
                    } else {
                        chain_cur
                    };
                    if let Some(&entry) = named_chain.get(cur.0) {
                        self.references.push(rel_item(
                            owner,
                            reference,
                            ref_relation(nodes, entry.span, reference),
                        ));
                        if entry.next.0 == usize::MAX {
                            chain_cur = GroupNodeIdx(usize::MAX);
                            ref_idx += 1;
                        } else {
                            chain_cur = entry.next;
                        }
                    } else {
                        chain_cur = GroupNodeIdx(usize::MAX);
                        ref_idx += 1;
                    }
                }
            }
        }
    }

    /// Classify contiguous multi-codepoint sequences inside a regex character class.
    fn collect_sequences(&mut self, body: &[CharacterClassContents<'_>], owner: Span) {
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
                    self.sequences.push(rel_item(
                        owner,
                        Span::new(left.span.start, next.span.end),
                        seq,
                    ));
                }
                if left.value == 0x200d
                    && let PrefixStart::At(start) = prefix
                {
                    self.sequences.push(rel_item(
                        owner,
                        Span::new(start.0, next.span.end),
                        PatternSequence::JoinedCluster,
                    ));
                }
                prefix = PrefixStart::At(OxcBytePos(left.span.start));
            }
            prev = PrevChar::Char(next);
        }
    }

    /// Collect regex character, class, backreference, and sequence items from parsed nodes.
    pub(super) fn collect(
        source: SourceText<'_>,
        owner: Span,
        nodes: &[RegExpAstKind<'_>],
    ) -> Self {
        let mut items = Self {
            characters: Vec::with_capacity(nodes.len()),
            classes: Vec::with_capacity(4),
            references: Vec::with_capacity(4),
            sequences: Vec::with_capacity(4),
        };
        let mut group_spans: Vec<Span> = Vec::with_capacity(4);
        let mut named_heads: FxHashMap<GroupLabel<'_>, NamedGroupChain> =
            FxHashMap::with_hasher(FxBuildHasher);
        let mut named_chain: Vec<NamedGroupNode> = Vec::with_capacity(4);
        for node in nodes {
            if let RegExpAstKind::CapturingGroup(group) = node {
                group_spans.push(group.span);
                if let Some(label) = group.name.as_deref() {
                    let entry_idx = GroupNodeIdx(named_chain.len());
                    named_chain.push(NamedGroupNode {
                        span: group.span,
                        next: GroupNodeIdx(usize::MAX),
                    });
                    let key = GroupLabel(label);
                    if let Some(chain) = named_heads.get_mut(&key) {
                        if let Some(prev) = named_chain.get_mut(chain.tail.0) {
                            prev.next = entry_idx;
                        }
                        chain.tail = entry_idx;
                    } else {
                        named_heads.extend([(
                            key,
                            NamedGroupChain {
                                head: entry_idx,
                                tail: entry_idx,
                            },
                        )]);
                    }
                }
            }
        }
        let mut pending_refs: Vec<PendingRef> = Vec::with_capacity(4);
        for node in nodes {
            if let RegExpAstKind::Character(ch) = node {
                items
                    .characters
                    .push(rel_item(owner, ch.span, char_key(ch, source)));
            } else if let RegExpAstKind::CharacterClass(cls) = node {
                let class_kind = if cls.negative {
                    PatternClass::Negated
                } else if cls.body.is_empty() {
                    PatternClass::Empty
                } else {
                    PatternClass::Populated
                };
                items.classes.push(rel_item(owner, cls.span, class_kind));
                items.collect_sequences(&cls.body, owner);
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
                if let Some(chain) = named_heads.get(&GroupLabel(ref_node.name.as_str())) {
                    pending_refs.push(PendingRef::Chain {
                        head: chain.head,
                        reference: ref_node.span,
                    });
                }
            } else {
                // Other regex AST nodes do not emit character/class/reference items.
            }
        }
        items.resolve_pending_refs(owner, nodes, &named_chain, &pending_refs);
        items
    }
}

/// Classify a parsed regex character escape form.
fn char_key(character: &Character, source: SourceText<'_>) -> PatternCharEntry {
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
    PatternCharEntry {
        escape,
        code_point: CodePoint(character.value),
    }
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
    At(OxcBytePos),
}

/// Matched multi-codepoint sequence category between two adjacent class characters.
enum SeqMatch {
    /// Pair does not form a tracked multi-codepoint sequence.
    None,
    /// Pair forms a tracked multi-codepoint sequence.
    Matched(PatternSequence),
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
