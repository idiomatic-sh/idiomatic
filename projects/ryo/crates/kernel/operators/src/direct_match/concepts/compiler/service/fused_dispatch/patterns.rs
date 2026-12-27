//! Exact-text, regex, length, negative-prefix, and line-number discriminator extraction for `FusedBucket`.

mod synth;

use self::synth::{
    compiled_regex_to_pattern, first_needle_group_regex, format_first_byte_pattern,
    format_prefix_pattern,
};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, ClauseFastGate, CompiledRegex, LineExact,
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

/// Expands all set bits in `mask` into `(owner_kind, cid)` entries, returning `Flag::Raised` if non-empty.
pub(super) fn push_owner_kind_mask(
    mask: &KindMask,
    cid: ClauseId,
    out: &mut Vec<(KindBits, ClauseId)>,
) -> Flag {
    let words: &[u64; 16] = mask.as_ref();
    let mut pushed = Flag::Lowered;
    let mut word_idx = 0_usize;
    let mut bits = words[0];
    loop {
        if bits == 0 {
            word_idx += 1;
            let Some(&next) = words.get(word_idx) else {
                break;
            };
            bits = next;
            continue;
        }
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

/// Maximum exact-word set size routed to the O(1) `ExactClauseMap` hash table.
const MAX_EXACT_WORDS: usize = 64;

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

/// Closed selection state for an exact byte-slice membership set.
enum ExactSelection<'a> {
    /// No exact word set found yet.
    Absent,
    /// Smallest exact word set selected so far.
    Selected(&'a [Box<[u8]>]),
}

/// Closed selection state for a primary regex discriminator (zero-allocation during scanning).
enum RegexSelection<'a> {
    /// No regex discriminator found yet.
    Absent,
    /// Borrowed regex pattern string.
    Borrowed(&'a str),
    /// Anchored byte prefix deferred until finalization.
    Prefix(&'a [u8]),
    /// Compiled regex deferred until finalization.
    Compiled(&'a CompiledRegex),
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

    /// Reports whether any discriminator candidate has been recorded.
    const fn has_any(&self) -> Flag {
        if !matches!(self.best_exact, ExactSelection::Absent)
            || !matches!(self.best_regex, RegexSelection::Absent)
            || !matches!(self.exact_line, ExactLineSelection::Absent)
            || !matches!(self.exclude_prefix, ExcludePrefixSelection::Absent)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Records all exact-source word groups from a `CheckSource` instruction without allocating.
    fn record_source_groups(&mut self, groups: &'a [Box<[Box<[u8]>]>]) {
        for group in groups {
            let words = group.as_ref();
            if words.is_empty() || words.len() > MAX_EXACT_WORDS {
                continue;
            }
            let replace = match self.best_exact {
                ExactSelection::Absent => true,
                ExactSelection::Selected(prev) => words.len() < prev.len(),
            };
            if replace {
                self.best_exact = ExactSelection::Selected(words);
            }
        }
    }

    /// Records all compiled regex checks from a `CheckRegex` or token-root list without allocating.
    fn record_regex_list(&mut self, matches: &'a [CompiledRegex]) {
        for re in matches {
            if let CompiledRegex::ExactOneOf(set) = re
                && !set.is_empty()
                && set.len() <= MAX_EXACT_WORDS
            {
                let words = set.as_ref();
                let replace = match self.best_exact {
                    ExactSelection::Absent => true,
                    ExactSelection::Selected(prev) => words.len() < prev.len(),
                };
                if replace {
                    self.best_exact = ExactSelection::Selected(words);
                }
            } else if matches!(self.best_regex, RegexSelection::Absent) {
                self.best_regex = RegexSelection::Compiled(re);
            } else {
                // Keep the first recorded regex discriminator.
            }
        }
    }

    /// Scans leading VM operations targeting `target_reg` (before any axis op) without allocating.
    fn scan_vm_ops(&mut self, ops: &'a [VmOp], target_reg: u8) {
        for op in ops {
            match op {
                VmOp::CheckSource { reg, data } if *reg == target_reg => {
                    self.record_source_groups(&data.allow);
                }
                VmOp::CapturePattern { reg, pattern, .. } if *reg == target_reg => {
                    if let CapturePattern::Group(re) = pattern.as_ref()
                        && matches!(self.best_regex, RegexSelection::Absent)
                    {
                        self.best_regex = RegexSelection::Borrowed(re.as_str());
                    }
                }
                VmOp::CheckPrefix { reg, prefix } if *reg == target_reg => {
                    if !prefix.is_empty() && matches!(self.best_regex, RegexSelection::Absent) {
                        self.best_regex = RegexSelection::Prefix(prefix.as_ref());
                    }
                }
                VmOp::ExcludePrefix { reg, prefix } if *reg == target_reg => {
                    if !prefix.is_empty()
                        && matches!(self.exclude_prefix, ExcludePrefixSelection::Absent)
                    {
                        self.exclude_prefix = ExcludePrefixSelection::Prefix(prefix.as_ref());
                    }
                }
                VmOp::CheckLine {
                    reg,
                    exact: LineExact::Exact(line_num),
                    ..
                } if *reg == target_reg => {
                    if matches!(self.exact_line, ExactLineSelection::Absent) {
                        self.exact_line = ExactLineSelection::Line(line_num.0);
                    }
                }
                VmOp::CheckRegex { reg, data } if *reg == target_reg => {
                    self.record_regex_list(&data.matches);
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

    /// Convert the highest-selectivity recorded candidate into a `ClauseDiscriminator`.
    fn into_discriminator(self) -> ClauseDiscriminator<'a> {
        if let ExactSelection::Selected(exact) = self.best_exact {
            return ClauseDiscriminator::Exact(exact);
        }
        match self.best_regex {
            RegexSelection::Borrowed(pat) => return ClauseDiscriminator::BorrowedRegex(pat),
            RegexSelection::Prefix(prefix) => {
                return ClauseDiscriminator::OwnedRegex(format_prefix_pattern(prefix));
            }
            RegexSelection::Compiled(re) => return compiled_regex_to_pattern(re),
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

/// Extracts the most selective structural discriminator from `clause` before any axis op.
///
/// Never synthesizes an unconditional empty regex (`"(?-u:)"`); returns `ClauseDiscriminator::None`
/// when no genuine lexical, length, negative-prefix, or exact-line discriminator exists.
pub(super) fn extract_clause_discriminator(
    clause: &CompiledClause,
    gate: ClauseFastGate,
) -> ClauseDiscriminator<'_> {
    let mut acc = RootDiscriminators::empty();
    acc.scan_vm_ops(&clause.vm.ops, 0);
    if let TokenRootPresence::Token(tr) = &clause.token_root {
        acc.record_regex_list(&tr.root_matches);
    }
    let primary = acc.into_discriminator();
    if !matches!(primary, ClauseDiscriminator::None) {
        return primary;
    }
    if let Some(pat) = first_needle_group_regex(&clause.root_needles) {
        return ClauseDiscriminator::OwnedRegex(pat);
    }
    if clause.first_byte != [u64::MAX; 2] {
        return ClauseDiscriminator::OwnedRegex(format_first_byte_pattern(
            clause.first_byte,
            gate.min_len,
        ));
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
    let mut found: Option<(Navigation, RootDiscriminators<'_>)> = None;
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
            acc.scan_vm_ops(sub_ops, data.dst);
            if acc.has_any() == Flag::Raised {
                found = Some((data.nav, acc));
                break;
            }
        }
    }
    let Some((nav, acc)) = found else {
        return LineNeighborDiscriminator::None;
    };
    let disc = acc.into_discriminator();
    if matches!(disc, ClauseDiscriminator::None) {
        return LineNeighborDiscriminator::None;
    }
    match nav {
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
    }
}
