//! Exact-text, regex, length, negative-prefix, and line-number discriminator extraction for `FusedBucket`.

use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, ClauseFastGate, CompiledNeedle, CompiledRegex, LineExact,
    RequiredNeedle,
};
use crate::direct_match::schema::internal::TokenRootPresence;
use crate::direct_match::schema::{ClauseId, CompiledClause};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchElement, Navigation};

/// Tracks Unicode case-fold characters that must be included alongside ASCII literals.
#[derive(Clone, Copy)]
pub(super) struct UnicodeFoldFlags {
    /// Whether U+212A (KELVIN SIGN) may match an extracted literal class.
    pub(super) kelvin: Flag,
    /// Whether U+017F (LATIN SMALL LETTER LONG S) may match an extracted literal class.
    pub(super) long_s: Flag,
}

impl UnicodeFoldFlags {
    /// Returns flags with both Unicode fold markers lowered.
    pub(super) const fn lowered() -> Self {
        Self {
            kelvin: Flag::Lowered,
            long_s: Flag::Lowered,
        }
    }

    /// Unions `other` into `self`.
    pub(super) fn merge(&mut self, other: Self) {
        if other.kelvin == Flag::Raised {
            self.kelvin = Flag::Raised;
        }
        if other.long_s == Flag::Raised {
            self.long_s = Flag::Raised;
        }
    }
}

/// Expands all set bits in one 64-bit word of a `KindMask` into `(owner_kind, cid)` entries.
fn push_owner_kind_word(
    word_idx: usize,
    mut bits: u64,
    cid: ClauseId,
    out: &mut Vec<(KindBits, ClauseId)>,
) -> Flag {
    let mut pushed = Flag::Lowered;
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        if let Ok(raw) = u16::try_from((word_idx << 6_u32) | bit) {
            out.push((KindBits(raw), cid));
            pushed = Flag::Raised;
        }
    }
    pushed
}

/// Expands all set bits in `mask` into `(owner_kind, cid)` entries, returning `Flag::Raised` if non-empty.
pub(super) fn push_owner_kind_mask(
    mask: &KindMask,
    cid: ClauseId,
    out: &mut Vec<(KindBits, ClauseId)>,
) -> Flag {
    let words: &[u64; 16] = mask.as_ref();
    let mut pushed = Flag::Lowered;
    for (word_idx, &word) in words.iter().enumerate() {
        if push_owner_kind_word(word_idx, word, cid, out) == Flag::Raised {
            pushed = Flag::Raised;
        }
    }
    pushed
}

/// Maximum exact-word set size routed to the O(1) `ExactClauseMap` hash table.
const MAX_EXACT_WORDS: usize = 64;
/// Lowercase hexadecimal ASCII digits for raw-byte regex escapes.
const HEX_DIGITS: [u8; 16] = *b"0123456789abcdef";

/// Structural discriminator extracted from a token-root or line-root clause.
pub(super) enum ClauseDiscriminator<'a> {
    /// Exact byte-slice membership (indexed into O(1) `ExactClauseMap`).
    Exact(&'a [Box<[u8]>]),
    /// Borrowed root regex pattern string (indexed into fused `RegexSet` chunks).
    BorrowedRegex(&'a str),
    /// Synthesized byte regex pattern string (indexed into fused `RegexSet` chunks).
    OwnedRegex(String),
    /// Arbitrary-length negative prefix (`!hay.starts_with(prefix)` -> `ExcludePrefixIndex`).
    ExcludePrefix(&'a [u8]),
    /// Positive minimum byte length (`min_len >= 1` -> `MinLenIndex`).
    MinLen(u16),
    /// Exact 1-based line number (`CheckLine { exact: Exact(n) }` -> `ExactLineMap`).
    ExactLine(usize),
    /// Owning AST node kind mask for AST-owned token roots (`OwnerKindMap`).
    OwnerKinds(&'a KindMask),
    /// No lexical, length, prefix-exclusion, line-number, or owner-kind discriminator was found.
    None,
}

/// Neighbor-line discriminator extracted from a positive `Prev` or `Next` line edge.
pub(super) enum LineNeighborDiscriminator<'a> {
    /// No positive `Prev` or `Next` line discriminator exists.
    None,
    /// Discriminated on the immediately preceding line (`Prev` -> target `line_idx + 1`).
    Prev(ClauseDiscriminator<'a>),
    /// Discriminated on the immediately following line (`Next` -> target `line_idx - 1`).
    Next(ClauseDiscriminator<'a>),
}

/// Result of synthesizing a raw-byte regex from a required needle disjunction group.
enum NeedlePattern {
    /// Needle group is empty or contains an empty needle and cannot form a regex.
    Absent,
    /// Valid raw-byte regex pattern.
    Pattern(String),
}

/// Closed selection state for an exact byte-slice membership set.
enum ExactSelection<'a> {
    /// No exact word set found yet.
    Absent,
    /// Smallest exact word set selected so far.
    Selected(&'a [Box<[u8]>]),
}

/// Closed selection state for a primary regex discriminator.
enum RegexSelection<'a> {
    /// No regex discriminator found yet.
    Absent,
    /// Borrowed regex pattern string.
    Borrowed(&'a str),
    /// Anchored byte prefix deferred until finalization to avoid per-iteration string allocation.
    Prefix(&'a [u8]),
    /// Synthesized regex pattern string.
    Owned(String),
}

/// Closed selection state for an arbitrary-length excluded prefix.
enum ExcludePrefixSelection<'a> {
    /// No excluded prefix found yet.
    Absent,
    /// Excluded byte prefix selected from `VmOp::ExcludePrefix`.
    Prefix(&'a [u8]),
}

/// Closed selection state for a 1-based exact line number.
enum ExactLineSelection {
    /// No exact line-number constraint found yet.
    Absent,
    /// Required 1-based line number.
    Line(usize),
}

/// Accumulated root-level discriminator candidates scanned from VM operations (zero `Option` fields).
struct RootDiscriminators<'a> {
    /// Smallest exact byte-slice membership set found on the inspected register.
    best_exact: ExactSelection<'a>,
    /// Primary regex discriminator found on the inspected register.
    best_regex: RegexSelection<'a>,
    /// Arbitrary-length excluded prefix found on the inspected register.
    exclude_prefix: ExcludePrefixSelection<'a>,
    /// Exact 1-based line number found on the inspected register.
    exact_line: ExactLineSelection,
}

impl<'a> RootDiscriminators<'a> {
    /// Construct an empty discriminator accumulator.
    const fn empty() -> Self {
        Self {
            best_exact: ExactSelection::Absent,
            best_regex: RegexSelection::Absent,
            exclude_prefix: ExcludePrefixSelection::Absent,
            exact_line: ExactLineSelection::Absent,
        }
    }

    /// Record a smaller exact-word set when eligible.
    fn record_exact(&mut self, words: &'a [Box<[u8]>]) {
        if words.is_empty() || words.len() > MAX_EXACT_WORDS {
            return;
        }
        let replace = match self.best_exact {
            ExactSelection::Absent => true,
            ExactSelection::Selected(prev) => words.len() < prev.len(),
        };
        if replace {
            self.best_exact = ExactSelection::Selected(words);
        }
    }

    /// Record a primary regex discriminator if none is recorded yet.
    fn record_regex(&mut self, disc: ClauseDiscriminator<'a>) {
        if matches!(self.best_regex, RegexSelection::Absent) {
            match disc {
                ClauseDiscriminator::Exact(words) => self.record_exact(words),
                ClauseDiscriminator::BorrowedRegex(pat) => {
                    self.best_regex = RegexSelection::Borrowed(pat);
                }
                ClauseDiscriminator::OwnedRegex(pat) => {
                    self.best_regex = RegexSelection::Owned(pat);
                }
                ClauseDiscriminator::ExcludePrefix(prefix) => {
                    if matches!(self.exclude_prefix, ExcludePrefixSelection::Absent) {
                        self.exclude_prefix = ExcludePrefixSelection::Prefix(prefix);
                    }
                }
                ClauseDiscriminator::ExactLine(line) => {
                    if matches!(self.exact_line, ExactLineSelection::Absent) {
                        self.exact_line = ExactLineSelection::Line(line);
                    }
                }
                ClauseDiscriminator::MinLen(_)
                | ClauseDiscriminator::OwnerKinds(_)
                | ClauseDiscriminator::None => {}
            }
        }
    }

    /// Convert the highest-selectivity recorded candidate into a `ClauseDiscriminator`.
    fn into_discriminator(self) -> ClauseDiscriminator<'a> {
        if let ExactSelection::Selected(exact) = self.best_exact {
            return ClauseDiscriminator::Exact(exact);
        }
        match self.best_regex {
            RegexSelection::Borrowed(pat) => return ClauseDiscriminator::BorrowedRegex(pat),
            RegexSelection::Prefix(prefix) => {
                let mut pat = String::from("(?-u:\\A");
                push_escaped_bytes(&mut pat, prefix);
                pat.push(')');
                return ClauseDiscriminator::OwnedRegex(pat);
            }
            RegexSelection::Owned(pat) => return ClauseDiscriminator::OwnedRegex(pat),
            RegexSelection::Absent => {}
        }
        if let ExactLineSelection::Line(line) = self.exact_line {
            return ClauseDiscriminator::ExactLine(line);
        }
        if let ExcludePrefixSelection::Prefix(prefix) = self.exclude_prefix {
            return ClauseDiscriminator::ExcludePrefix(prefix);
        }
        ClauseDiscriminator::None
    }
}

/// Appends `\xHH` for `byte` to `out` without fallible formatting.
fn push_hex_escape(out: &mut String, byte: u8) {
    out.push_str("\\x");
    let hi = HEX_DIGITS
        .get(usize::from(byte >> 4_u8))
        .copied()
        .unwrap_or(b'0');
    let lo = HEX_DIGITS
        .get(usize::from(byte & 0x0f_u8))
        .copied()
        .unwrap_or(b'0');
    out.push(char::from(hi));
    out.push(char::from(lo));
}

/// Escapes an arbitrary byte slice into a raw-byte `(?-u:...)` regex literal.
fn push_escaped_bytes(out: &mut String, bytes: &[u8]) {
    for &byte in bytes {
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            out.push(char::from(byte));
        } else {
            push_hex_escape(out, byte);
        }
    }
}

/// Appends hexadecimal character-class ranges for all set bits in `mask` onto `out`.
fn push_ascii_class_ranges(out: &mut String, mask: [u64; 2]) {
    let mut in_range = false;
    let mut start = 0_u8;
    for byte in 0_u8..=128_u8 {
        let set = byte < 128 && {
            let word = if byte < 64 { mask[0] } else { mask[1] };
            (word & (1_u64 << (byte & 63_u8))) != 0
        };
        if set && !in_range {
            start = byte;
            in_range = true;
        } else if !set && in_range {
            let end = byte.saturating_sub(1);
            push_hex_escape(out, start);
            if start != end {
                out.push('-');
                push_hex_escape(out, end);
            }
            in_range = false;
        } else {
            // Continuation of set or unset run.
        }
    }
}

/// Formats a 128-bit ASCII bitmask as a raw-byte character class `[...]`.
fn format_ascii_class(mask: [u64; 2]) -> String {
    let mut out = String::from("[");
    push_ascii_class_ranges(&mut out, mask);
    if out.len() == 1 {
        return String::from("[^\\x00-\\xff]");
    }
    out.push(']');
    out
}

/// Formats a 128-bit ASCII first-byte bitmask together with `\x80-\xff` non-ASCII lead bytes.
fn format_first_byte_class(mask: [u64; 2]) -> String {
    let mut out = String::from("[");
    push_ascii_class_ranges(&mut out, mask);
    out.push_str("\\x80-\\xff]");
    out
}

/// Synthesizes a raw-byte regex equivalent to `CompiledRegex`.
fn compiled_regex_to_pattern(regex: &CompiledRegex) -> ClauseDiscriminator<'_> {
    match regex {
        CompiledRegex::Full(full) => ClauseDiscriminator::BorrowedRegex(full.regex.as_str()),
        CompiledRegex::StartsWith(prefix) => {
            let mut pat = String::from("(?-u:\\A");
            push_escaped_bytes(&mut pat, prefix);
            pat.push(')');
            ClauseDiscriminator::OwnedRegex(pat)
        }
        CompiledRegex::EndsWith(suffix) => {
            let mut pat = String::from("(?-u:");
            push_escaped_bytes(&mut pat, suffix);
            pat.push_str("\\z)");
            ClauseDiscriminator::OwnedRegex(pat)
        }
        CompiledRegex::ExactOneOf(set) => {
            if !set.is_empty() && set.len() <= MAX_EXACT_WORDS {
                return ClauseDiscriminator::Exact(set);
            }
            let mut pat = String::from("(?-u:\\A(?:");
            for (idx, word) in set.iter().enumerate() {
                if idx > 0 {
                    pat.push('|');
                }
                push_escaped_bytes(&mut pat, word);
            }
            pat.push_str(")\\z)");
            ClauseDiscriminator::OwnedRegex(pat)
        }
        CompiledRegex::SingleByteClass(mask) => {
            let cls = format_ascii_class(*mask);
            let mut pat = String::with_capacity(cls.len() + 10);
            pat.push_str("(?-u:\\A");
            pat.push_str(&cls);
            pat.push_str("\\z)");
            ClauseDiscriminator::OwnedRegex(pat)
        }
        CompiledRegex::PrefixAsciiClass(data) => {
            let cls = format_ascii_class(data.class);
            let mut pat = String::from("(?-u:\\A");
            push_escaped_bytes(&mut pat, &data.prefix);
            pat.push_str(&cls);
            pat.push('{');
            pat.push_str(&data.min_rep.to_string());
            pat.push_str(",}\\z)");
            ClauseDiscriminator::OwnedRegex(pat)
        }
        CompiledRegex::AnyAsciiOrWords(data) => {
            let mut pat = String::from("(?-u:");
            let mut has_alt = false;
            if data.mask != [0, 0] {
                pat.push_str(&format_ascii_class(data.mask));
                has_alt = true;
            }
            for word in &data.words {
                if has_alt {
                    pat.push('|');
                }
                push_escaped_bytes(&mut pat, word);
                has_alt = true;
            }
            if !has_alt {
                pat.push_str("[^\\x00-\\xff]");
            }
            pat.push(')');
            ClauseDiscriminator::OwnedRegex(pat)
        }
        CompiledRegex::StartsWithOneOf(data) => {
            let mut pat = String::from("(?-u:\\A(?:");
            for (idx, prefix) in data.prefixes.iter().enumerate() {
                if idx > 0 {
                    pat.push('|');
                }
                push_escaped_bytes(&mut pat, prefix);
            }
            pat.push_str("))");
            ClauseDiscriminator::OwnedRegex(pat)
        }
    }
}

/// Synthesizes a raw-byte regex from a required needle disjunction group, if non-empty.
fn needle_group_to_regex(alts: &[CompiledNeedle]) -> NeedlePattern {
    if alts.is_empty() || alts.iter().any(|alt| matches!(alt, CompiledNeedle::Empty)) {
        return NeedlePattern::Absent;
    }
    let mut pat = String::from("(?-u:");
    for (idx, alt) in alts.iter().enumerate() {
        if idx > 0 {
            pat.push('|');
        }
        match alt {
            CompiledNeedle::Empty => return NeedlePattern::Absent,
            CompiledNeedle::Byte(byte) => push_hex_escape(&mut pat, *byte),
            CompiledNeedle::NonAscii => pat.push_str("[\\x80-\\xff]"),
            CompiledNeedle::Finder(bytes, _) => push_escaped_bytes(&mut pat, bytes),
        }
    }
    pat.push(')');
    NeedlePattern::Pattern(pat)
}

/// Records a `CompiledRegex` candidate into `acc`.
fn record_compiled_regex<'a>(re: &'a CompiledRegex, acc: &mut RootDiscriminators<'a>) {
    if let CompiledRegex::ExactOneOf(set) = re
        && !set.is_empty()
        && set.len() <= MAX_EXACT_WORDS
    {
        acc.record_exact(set.as_ref());
    } else {
        acc.record_regex(compiled_regex_to_pattern(re));
    }
}

/// Records all exact-source word groups from a `CheckSource` instruction into `acc`.
fn record_source_groups<'a>(groups: &'a [Box<[Box<[u8]>]>], acc: &mut RootDiscriminators<'a>) {
    for group in groups {
        acc.record_exact(group.as_ref());
    }
}

/// Records all compiled regex checks from a `CheckRegex` instruction into `acc`.
fn record_regex_list<'a>(matches: &'a [CompiledRegex], acc: &mut RootDiscriminators<'a>) {
    for re in matches {
        record_compiled_regex(re, acc);
    }
}

/// Scans leading VM operations targeting `target_reg` (before any axis op) into `acc`.
fn scan_reg_vm_ops<'a>(ops: &'a [VmOp], target_reg: u8, acc: &mut RootDiscriminators<'a>) {
    for op in ops {
        match op {
            VmOp::CheckSource { reg, data } if *reg == target_reg => {
                record_source_groups(&data.allow, acc);
            }
            VmOp::CapturePattern { reg, pattern, .. } if *reg == target_reg => {
                if let CapturePattern::Group(re) = pattern.as_ref() {
                    acc.record_regex(ClauseDiscriminator::BorrowedRegex(re.as_str()));
                }
            }
            VmOp::CheckPrefix { reg, prefix } if *reg == target_reg => {
                if !prefix.is_empty() && matches!(acc.best_regex, RegexSelection::Absent) {
                    acc.best_regex = RegexSelection::Prefix(prefix.as_ref());
                }
            }
            VmOp::ExcludePrefix { reg, prefix } if *reg == target_reg => {
                if !prefix.is_empty()
                    && matches!(acc.exclude_prefix, ExcludePrefixSelection::Absent)
                {
                    acc.exclude_prefix = ExcludePrefixSelection::Prefix(prefix.as_ref());
                }
            }
            VmOp::CheckLine {
                reg,
                exact: LineExact::Exact(line_num),
                ..
            } if *reg == target_reg => {
                if matches!(acc.exact_line, ExactLineSelection::Absent) {
                    acc.exact_line = ExactLineSelection::Line(line_num.0);
                }
            }
            VmOp::CheckRegex { reg, data } if *reg == target_reg => {
                record_regex_list(&data.matches, acc);
            }
            VmOp::FieldNode { .. }
            | VmOp::FieldNodeMulti(_)
            | VmOp::ParentNode { .. }
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_)
            | VmOp::EndSub
            | VmOp::Emit => break,
            VmOp::CaptureWhole { .. }
            | VmOp::CapturePattern { .. }
            | VmOp::CheckPrefix { .. }
            | VmOp::ExcludePrefix { .. }
            | VmOp::CheckFactNum { .. }
            | VmOp::CheckFactBytes { .. }
            | VmOp::CheckFact { .. }
            | VmOp::CheckFactOr { .. }
            | VmOp::CheckFieldIndex { .. }
            | VmOp::CheckTag { .. }
            | VmOp::CheckOp { .. }
            | VmOp::CheckSource { .. }
            | VmOp::CheckLine { .. }
            | VmOp::CheckRegex { .. }
            | VmOp::CheckJoin { .. }
            | VmOp::CheckTupleSet(_) => {}
        }
    }
}

/// Extracts the most selective structural discriminator from `clause` before any axis op.
///
/// Never synthesizes an unconditional empty regex (`"(?-u:)"`); returns `ClauseDiscriminator::None`
/// when no genuine lexical, length, negative-prefix, or exact-line discriminator exists.
pub(super) fn extract_clause_discriminator(
    clause: &CompiledClause,
    gate: ClauseFastGate,
) -> ClauseDiscriminator<'_> {
    let mut acc = RootDiscriminators::empty();
    scan_reg_vm_ops(&clause.vm.ops, 0, &mut acc);
    if let TokenRootPresence::Token(tr) = &clause.token_root {
        for re in &tr.root_matches {
            record_compiled_regex(re, &mut acc);
        }
    }
    let primary = acc.into_discriminator();
    if !matches!(primary, ClauseDiscriminator::None) {
        return primary;
    }
    for RequiredNeedle::AnyOf(alts) in &clause.root_needles {
        if let NeedlePattern::Pattern(pat) = needle_group_to_regex(alts) {
            return ClauseDiscriminator::OwnedRegex(pat);
        }
    }
    if clause.first_byte != [u64::MAX; 2] {
        let cls = format_first_byte_class(clause.first_byte);
        let mut pat = String::with_capacity(cls.len() + 16);
        if gate.min_len > 0 {
            pat.push_str("(?-u:\\A");
            pat.push_str(&cls);
            pat.push(')');
        } else {
            pat.push_str("(?-u:\\A(?:\\z|");
            pat.push_str(&cls);
            pat.push_str("))");
        }
        return ClauseDiscriminator::OwnedRegex(pat);
    }
    if gate.min_len > 0 {
        return ClauseDiscriminator::MinLen(gate.min_len);
    }
    if let TokenRootPresence::Token(tr) = &clause.token_root
        && tr.flat_scope == Flag::Lowered
        && tr.has_owner_kinds == Flag::Raised
    {
        return ClauseDiscriminator::OwnerKinds(&tr.owner_kinds);
    }
    ClauseDiscriminator::None
}

/// Extracts a discriminator from a direct positive `Prev` or `Next` line-sibling edge when a line
/// clause constrains only an adjacent line rather than the matched line itself.
pub(super) fn extract_line_neighbor_discriminator(
    clause: &CompiledClause,
) -> LineNeighborDiscriminator<'_> {
    for (pc, op) in clause.vm.ops.iter().enumerate() {
        if let VmOp::SiblingAxis(data) = op
            && data.src == 0
            && data.element == MatchElement::Line
            && matches!(data.nav, Navigation::Prev | Navigation::Next)
            && matches!(
                data.exec,
                AxisExec::ProbeExists | AxisExec::StreamExists | AxisExec::StreamFirst
            )
            && let Some(sub_ops) = clause.vm.ops.get(pc + 1..)
        {
            let mut acc = RootDiscriminators::empty();
            scan_reg_vm_ops(sub_ops, data.dst, &mut acc);
            let disc = acc.into_discriminator();
            if !matches!(disc, ClauseDiscriminator::None) {
                return match data.nav {
                    Navigation::Prev => LineNeighborDiscriminator::Prev(disc),
                    Navigation::Next => LineNeighborDiscriminator::Next(disc),
                    Navigation::Field(_)
                    | Navigation::Child
                    | Navigation::Descendant
                    | Navigation::Nearest
                    | Navigation::Parent
                    | Navigation::Ancestor
                    | Navigation::After
                    | Navigation::Before
                    | Navigation::Prior
                    | Navigation::Leading
                    | Navigation::Declaration
                    | Navigation::Shadowed => LineNeighborDiscriminator::None,
                };
            }
        }
    }
    LineNeighborDiscriminator::None
}
