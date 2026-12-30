//! Exact-text, regex, length, negative-prefix, and line-number discriminator extraction for `FusedBucket`.

use super::fused_dispatch_synth;
use crate::direct_match::concepts::compiler_screening::types::{
    ClauseDiscriminator, ExactLineSelection, ExactSelection, ExcludePrefixSelection,
    LineNeighborDiscriminator, OwnerKindEntries, RegexSelection, RootDiscriminators, SourceGroups,
    SynthesizedPattern,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerBytes, CompilerStr, FirstByteMask, KindCodeKey, WordSlice,
};
use crate::direct_match::concepts::compiler_vm::types::VmReg;
use crate::direct_match::concepts::program_ir::schema::{TokenRootPresence, TokenRootVm};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, ClauseFastGate, ClauseId, CompiledRegex, LineExact,
};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::schema::CompiledClause;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchElement, Navigation};

/// Maximum exact-word set size routed to the O(1) `ExactClauseMap` hash table.
const MAX_EXACT_WORDS: usize = 64;

/// Expands all set bits in `mask` into `(owner_kind, cid)` entries, returning `Flag::Raised` if non-empty.
pub(super) fn push_owner_kind_mask(
    mask: &KindMask,
    cid: ClauseId,
    out: &mut OwnerKindEntries,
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
            out.0.push((KindBits(raw), cid));
            pushed = Flag::Raised;
        }
    }
    pushed
}

/// Constructs an empty root-discriminator accumulator.
const fn empty_root_discriminators<'a>() -> RootDiscriminators<'a> {
    RootDiscriminators {
        best_exact: ExactSelection::Absent,
        best_regex: RegexSelection::Absent,
        exclude_prefix: ExcludePrefixSelection::Absent,
        exact_line: ExactLineSelection::Absent,
    }
}

/// Reports whether any discriminator candidate has been recorded in `acc`.
const fn has_any_discriminator(acc: &RootDiscriminators<'_>) -> Flag {
    if !matches!(acc.best_exact, ExactSelection::Absent)
        || !matches!(acc.best_regex, RegexSelection::Absent)
        || !matches!(acc.exact_line, ExactLineSelection::Absent)
        || !matches!(acc.exclude_prefix, ExcludePrefixSelection::Absent)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Records all exact-source word groups from a `CheckSource` instruction without allocating.
fn merge_source_groups<'a>(
    mut acc: RootDiscriminators<'a>,
    groups: SourceGroups<'a>,
) -> RootDiscriminators<'a> {
    for group in groups.0 {
        let words = group.as_ref();
        if words.is_empty() || words.len() > MAX_EXACT_WORDS {
            continue;
        }
        let replace = match acc.best_exact {
            ExactSelection::Absent => true,
            ExactSelection::Selected(prev) => words.len() < prev.0.len(),
        };
        if replace {
            acc.best_exact = ExactSelection::Selected(WordSlice(words));
        }
    }
    acc
}

/// Records all compiled regex checks from a `CheckRegex` or token-root list without allocating.
fn merge_regex_list<'a>(
    mut acc: RootDiscriminators<'a>,
    matches: &'a [CompiledRegex],
) -> RootDiscriminators<'a> {
    for re in matches {
        if let CompiledRegex::ExactOneOf(set) = re
            && !set.is_empty()
            && set.len() <= MAX_EXACT_WORDS
        {
            let words = set.as_ref();
            let replace = match acc.best_exact {
                ExactSelection::Absent => true,
                ExactSelection::Selected(prev) => words.len() < prev.0.len(),
            };
            if replace {
                acc.best_exact = ExactSelection::Selected(WordSlice(words));
            }
        } else if matches!(acc.best_regex, RegexSelection::Absent) {
            acc.best_regex = RegexSelection::Compiled(re);
        } else {
            // Keep the first recorded regex discriminator.
        }
    }
    acc
}

/// Scans leading VM operations targeting `target_reg` (before any axis op) without allocating.
fn scan_vm_ops<'a>(ops: &'a [VmOp], target_reg: VmReg) -> RootDiscriminators<'a> {
    let mut acc = empty_root_discriminators();
    for op in ops {
        match op {
            VmOp::CheckSource { reg, data } if *reg == target_reg.0 => {
                acc = merge_source_groups(acc, SourceGroups(&data.allow));
            }
            VmOp::CapturePattern { reg, pattern, .. } if *reg == target_reg.0 => {
                if let CapturePattern::Group(re) = pattern.as_ref()
                    && matches!(acc.best_regex, RegexSelection::Absent)
                {
                    acc.best_regex = RegexSelection::Borrowed(CompilerStr(re.0.as_str()));
                }
            }
            VmOp::CheckPrefix { reg, prefix } if *reg == target_reg.0 => {
                if !prefix.is_empty() && matches!(acc.best_regex, RegexSelection::Absent) {
                    acc.best_regex = RegexSelection::Prefix(CompilerBytes(prefix.as_ref()));
                }
            }
            VmOp::ExcludePrefix { reg, prefix } if *reg == target_reg.0 => {
                if !prefix.is_empty()
                    && matches!(acc.exclude_prefix, ExcludePrefixSelection::Absent)
                {
                    acc.exclude_prefix =
                        ExcludePrefixSelection::Prefix(CompilerBytes(prefix.as_ref()));
                }
            }
            VmOp::CheckLine {
                reg,
                exact: LineExact::Exact(line_num),
                ..
            } if *reg == target_reg.0 => {
                if matches!(acc.exact_line, ExactLineSelection::Absent) {
                    acc.exact_line = ExactLineSelection::Line(Count(line_num.0));
                }
            }
            VmOp::CheckRegex { reg, data } if *reg == target_reg.0 => {
                acc = merge_regex_list(acc, &data.matches);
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
    acc
}

/// Converts the highest-selectivity recorded candidate into a `ClauseDiscriminator`.
fn into_discriminator(acc: RootDiscriminators<'_>) -> ClauseDiscriminator<'_> {
    if let ExactSelection::Selected(exact) = acc.best_exact {
        return ClauseDiscriminator::Exact(exact);
    }
    match acc.best_regex {
        RegexSelection::Borrowed(pat) => return ClauseDiscriminator::BorrowedRegex(pat),
        RegexSelection::Prefix(prefix) => {
            return ClauseDiscriminator::OwnedRegex(fused_dispatch_synth::format_prefix_pattern(
                prefix,
            ));
        }
        RegexSelection::Compiled(re) => {
            return fused_dispatch_synth::compiled_regex_to_pattern(re);
        }
        RegexSelection::Absent => {}
    }
    if let ExactLineSelection::Line(line) = acc.exact_line {
        return ClauseDiscriminator::ExactLine(line);
    }
    if let ExcludePrefixSelection::Prefix(prefix) = acc.exclude_prefix {
        return ClauseDiscriminator::ExcludePrefix(prefix);
    }
    ClauseDiscriminator::None
}

/// Extracts the most selective structural discriminator from `clause` before any axis op.
///
/// Never synthesizes an unconditional empty regex; returns `ClauseDiscriminator::None`
/// when no genuine lexical, length, negative-prefix, or exact-line discriminator exists.
pub(super) fn extract_clause_discriminator(
    clause: &CompiledClause,
    gate: ClauseFastGate,
) -> ClauseDiscriminator<'_> {
    let ops = match &clause.token_root {
        TokenRootPresence::Token(tr) => match &tr.vm {
            TokenRootVm::ClauseVm => clause.vm.ops.as_ref(),
            TokenRootVm::Dedicated(vm) => vm.ops.as_ref(),
        },
        TokenRootPresence::NodeOnly => clause.vm.ops.as_ref(),
    };
    let mut acc = scan_vm_ops(ops, VmReg(0));
    if let TokenRootPresence::Token(tr) = &clause.token_root {
        acc = merge_regex_list(acc, &tr.root_matches);
    }
    let primary = into_discriminator(acc);
    if !matches!(primary, ClauseDiscriminator::None) {
        return primary;
    }
    if let SynthesizedPattern::Pattern(pat) =
        fused_dispatch_synth::first_needle_group_regex(&clause.root_needles)
    {
        return ClauseDiscriminator::OwnedRegex(pat);
    }
    if clause.first_byte != [u64::MAX; 2] {
        return ClauseDiscriminator::OwnedRegex(fused_dispatch_synth::format_first_byte_pattern(
            FirstByteMask(clause.first_byte),
            KindCodeKey(gate.min_len),
        ));
    }
    if gate.min_len > 0 {
        return ClauseDiscriminator::MinLen(KindCodeKey(gate.min_len));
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
            let acc = scan_vm_ops(sub_ops, VmReg(data.dst));
            if has_any_discriminator(&acc) == Flag::Raised {
                let disc = into_discriminator(acc);
                if matches!(disc, ClauseDiscriminator::None) {
                    return LineNeighborDiscriminator::None;
                }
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
