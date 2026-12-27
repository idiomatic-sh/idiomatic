//! Required substring needle extraction and upward lifting for `CompiledShape` gates.

use super::super::super::constants::{ASCII_LIMIT, BACKSLASH_BYTES, WORD_MASK, WORD_SHIFT};
use super::super::super::types::{ByteSliceRef, CompilerByte};
use super::super::{classify, regex_opt};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, OpSpellingFilter,
    RequiredNeedle,
};
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, Navigation};
use ryo_relations::description::types::{
    ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};
use std::mem;

/// Constructs a `CompiledNeedle` from a borrowed byte slice without cloning single-byte slices.
fn needle_from_bytes(bytes: &[u8]) -> CompiledNeedle {
    match bytes {
        [] => CompiledNeedle::Empty,
        [single] => CompiledNeedle::Byte(*single),
        slice => CompiledNeedle::from(Box::<[u8]>::from(slice)),
    }
}

/// Pushes a disjunction needle group when `alts` has `<= 6` non-empty entries, discarding whether it was added.
fn add_nonempty_byte_set_needles_unchecked(alts: &[Box<[u8]>], out: &mut Vec<RequiredNeedle>) {
    match add_nonempty_byte_set_needles(alts, out) {
        Flag::Raised | Flag::Lowered => {}
    }
}

/// Pushes a disjunction needle group when `alts` has `<= 6` non-empty entries, returning `Flag::Raised` if handled.
fn add_nonempty_byte_set_needles(alts: &[Box<[u8]>], out: &mut Vec<RequiredNeedle>) -> Flag {
    if alts.len() > 6 {
        return Flag::Lowered;
    }
    let mut compiled = Vec::with_capacity(alts.len());
    for alt in alts {
        if alt.is_empty() {
            return Flag::Lowered;
        }
        compiled.push(needle_from_bytes(alt));
    }
    if !compiled.is_empty() {
        classify::add_needle(out, RequiredNeedle::AnyOf(compiled.into_boxed_slice()));
    }
    Flag::Raised
}

/// Appends single-byte needles for every set bit in one 64-bit ASCII mask word.
fn push_mask_word(out: &mut Vec<CompiledNeedle>, word_idx: usize, mut bits: u64) {
    while bits != 0 {
        let bit = bits.trailing_zeros();
        bits &= bits - 1;
        let raw = (word_idx << usize::from(WORD_SHIFT)) | usize::try_from(bit).unwrap_or(0);
        if let Ok(byte) = u8::try_from(raw) {
            out.push(CompiledNeedle::Byte(byte));
        }
    }
}

/// Expands a small ASCII bitmask (`<= max_bits` set bits) into single-byte needles.
fn mask_small_bytes(mask: [u64; 2], max_bits: u32) -> Box<[CompiledNeedle]> {
    let total = mask[0].count_ones() + mask[1].count_ones();
    if total == 0 || total > max_bits {
        return Box::new([]);
    }
    let mut out = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    push_mask_word(&mut out, 0, mask[0]);
    push_mask_word(&mut out, 1, mask[1]);
    out.into_boxed_slice()
}

/// Extracts required needles implied by positive compiled regex tests on a shape.
fn collect_regex_needles(matches: &[CompiledRegex], out: &mut Vec<RequiredNeedle>) {
    for re in matches {
        match re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix)
                if !prefix.is_empty() =>
            {
                classify::add_needle(
                    out,
                    RequiredNeedle::AnyOf(Box::new([needle_from_bytes(prefix)])),
                );
            }
            CompiledRegex::ExactOneOf(alts) => {
                add_nonempty_byte_set_needles_unchecked(alts, out);
            }
            CompiledRegex::SingleByteClass(mask) => {
                let bytes = mask_small_bytes(*mask, 4);
                if !bytes.is_empty() {
                    classify::add_needle(out, RequiredNeedle::AnyOf(bytes));
                }
            }
            CompiledRegex::PrefixAsciiClass(data) => {
                if !data.prefix.is_empty() {
                    classify::add_needle(
                        out,
                        RequiredNeedle::AnyOf(Box::new([needle_from_bytes(&data.prefix)])),
                    );
                } else if data.min_rep > 0 {
                    let bytes = mask_small_bytes(data.class, 4);
                    if !bytes.is_empty() {
                        classify::add_needle(out, RequiredNeedle::AnyOf(bytes));
                    }
                } else {
                    // Empty prefix with zero minimum repetition implies no required needle.
                }
            }
            CompiledRegex::AnyAsciiOrWords(data) => {
                if data.words.is_empty() {
                    let bytes = mask_small_bytes(data.mask, 4);
                    if !bytes.is_empty() {
                        classify::add_needle(out, RequiredNeedle::AnyOf(bytes));
                    }
                }
            }
            CompiledRegex::StartsWithOneOf(data) => {
                if add_nonempty_byte_set_needles(&data.prefixes, out) == Flag::Lowered
                    && data.has_first_byte == Flag::Raised
                {
                    let bytes = mask_small_bytes(data.first_byte, 2);
                    if !bytes.is_empty() {
                        classify::add_needle(out, RequiredNeedle::AnyOf(bytes));
                    }
                }
            }
            CompiledRegex::Full(data) => {
                if data.has_first_byte == Flag::Raised {
                    let bytes = mask_small_bytes(data.first_byte, 2);
                    if !bytes.is_empty() {
                        classify::add_needle(out, RequiredNeedle::AnyOf(bytes));
                    }
                }
            }
            CompiledRegex::StartsWith(_) | CompiledRegex::EndsWith(_) => {}
        }
    }
}

/// Returns [`Flag::Raised`] if `byte` may not appear verbatim in raw source under
/// `VerbatimOrBackslashEscaped` (YAML `'' -> '` escapes, folded block whitespace, or
/// TOML/Python dotted-name whitespace/quotes).
const fn is_non_verbatim_static_byte(byte: u8) -> Flag {
    if matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extracts required needles from a `StaticName` fact test.
fn collect_static_name_needles(ft: &CompiledFactTest, out: &mut Vec<RequiredNeedle>) {
    let case_invariant = |bytes: ByteSliceRef<'_>| {
        bytes
            .0
            .first()
            .is_some_and(|byte| matches!(byte, b'_' | b'$'))
            && bytes.0.iter().all(|&byte| {
                byte.is_ascii()
                    && !byte.is_ascii_alphabetic()
                    && is_non_verbatim_static_byte(byte) == Flag::Lowered
            })
    };
    let case_invariant_affix = |bytes: ByteSliceRef<'_>| {
        !bytes.0.is_empty()
            && bytes.0.iter().all(|&byte| {
                byte.is_ascii()
                    && !byte.is_ascii_alphabetic()
                    && is_non_verbatim_static_byte(byte) == Flag::Lowered
            })
            && bytes
                .0
                .iter()
                .any(|byte| matches!(byte, b'_' | b'$' | b'-'))
    };
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes))
            if case_invariant(ByteSliceRef(bytes)) =>
        {
            let alts = [
                CompiledNeedle::from(bytes.clone()),
                CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)),
                CompiledNeedle::NonAscii,
            ];
            classify::add_needle(out, RequiredNeedle::AnyOf(alts.into()));
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set))
            if !byte_set.is_empty()
                && byte_set.len() <= 5
                && byte_set
                    .iter()
                    .all(|bytes| case_invariant(ByteSliceRef(bytes))) =>
        {
            let mut alts: Vec<CompiledNeedle> = byte_set
                .iter()
                .map(|bytes| CompiledNeedle::from(bytes.clone()))
                .collect();
            alts.push(CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)));
            alts.push(CompiledNeedle::NonAscii);
            classify::add_needle(out, RequiredNeedle::AnyOf(alts.into_boxed_slice()));
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => {
            if let CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) = &**re
                && case_invariant_affix(ByteSliceRef(affix))
            {
                let alts = [
                    CompiledNeedle::from(affix.clone()),
                    CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)),
                    CompiledNeedle::NonAscii,
                ];
                classify::add_needle(out, RequiredNeedle::AnyOf(alts.into()));
            }
        }
        _ => {}
    }
}

/// Picks the rarest unescaped ASCII content byte from a decoded string literal.
fn pick_decoded_rare_byte(bytes: &[u8]) -> CompilerByte {
    bytes
        .iter()
        .copied()
        .filter(|&byte| {
            byte < ASCII_LIMIT
                && !matches!(
                    byte,
                    b' ' | b'\t' | b'\n' | b'\r' | b'\'' | b'"' | b'\\' | b'&'
                )
        })
        .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)))
        .map_or(CompilerByte(0), CompilerByte)
}

/// Pushes a decoded-string needle disjunction alongside escape sentinels `\\` and `&`.
fn push_decoded_bytes(out: &mut Vec<RequiredNeedle>, bytes: &[u8]) {
    if !bytes.is_empty() && bytes.len() <= 5 {
        let mut alts: Vec<CompiledNeedle> =
            bytes.iter().copied().map(CompiledNeedle::Byte).collect();
        alts.push(CompiledNeedle::Byte(b'\\'));
        alts.push(CompiledNeedle::Byte(b'&'));
        classify::add_needle(out, RequiredNeedle::AnyOf(alts.into_boxed_slice()));
    }
}

/// Inserts an ASCII byte into `rares` if not yet marked in `seen_mask`.
#[inline]
fn record_unique_ascii(byte: u8, seen_mask: &mut [u64; 2], rares: &mut Vec<u8>) {
    let word_idx = usize::from(byte >> WORD_SHIFT);
    let bit = 1_u64 << (byte & WORD_MASK);
    if let Some(word) = seen_mask.get_mut(word_idx)
        && (*word & bit) == 0
    {
        *word |= bit;
        rares.push(byte);
    }
}

/// Collects rare decoded bytes across `slices` and pushes them as a needle group when all match.
fn push_decoded_slice_set(slices: &[Box<[u8]>], out: &mut Vec<RequiredNeedle>) {
    if slices.is_empty() || slices.len() > 5 {
        return;
    }
    let mut rares = Vec::with_capacity(slices.len());
    let mut seen_mask = [0_u64; 2];
    for bytes in slices {
        let rare = pick_decoded_rare_byte(bytes);
        if rare.0 == 0 {
            return;
        }
        record_unique_ascii(rare.0, &mut seen_mask, &mut rares);
    }
    push_decoded_bytes(out, &rares);
}

/// Extracts unique rare decoded ASCII bytes from one HIR needle disjunction into `rares`.
fn collect_decoded_hir_alts(alts: &[CompiledNeedle], rares: &mut Vec<u8>) -> Flag {
    rares.clear();
    let mut seen_mask = [0_u64; 2];
    for alt in alts {
        let rare = match alt {
            CompiledNeedle::Byte(byte) => pick_decoded_rare_byte(&[*byte]),
            CompiledNeedle::Finder(bytes, _) => pick_decoded_rare_byte(bytes),
            CompiledNeedle::Empty | CompiledNeedle::NonAscii => CompilerByte(0),
        };
        if rare.0 == 0 {
            return Flag::Lowered;
        }
        record_unique_ascii(rare.0, &mut seen_mask, rares);
    }
    Flag::Raised
}

/// Extracts required decoded-string needles from a full regex pattern via HIR literal extraction.
fn collect_decoded_regex_hir_needles(pat_str: &str, out: &mut Vec<RequiredNeedle>) {
    let Ok(hir) = regex_syntax::parse(pat_str) else {
        return;
    };
    let mut tmp = Vec::new();
    regex_opt::extract_hir_needles(&hir, &mut tmp);
    let mut rares = Vec::new();
    for RequiredNeedle::AnyOf(alts) in &tmp {
        if alts.is_empty() || alts.len() > 5 {
            continue;
        }
        if collect_decoded_hir_alts(alts, &mut rares) == Flag::Raised {
            push_decoded_bytes(out, &rares);
        }
    }
}

/// Extracts required needles from a `StringDecoded` fact test.
fn collect_string_decoded_needles(ft: &CompiledFactTest, out: &mut Vec<RequiredNeedle>) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
            let rare = pick_decoded_rare_byte(bytes);
            if rare.0 != 0 {
                push_decoded_bytes(out, &[rare.0]);
            }
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
            push_decoded_slice_set(byte_set, out);
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                let rare = pick_decoded_rare_byte(prefix);
                if rare.0 != 0 {
                    push_decoded_bytes(out, &[rare.0]);
                }
            }
            CompiledRegex::ExactOneOf(alts) => push_decoded_slice_set(alts, out),
            CompiledRegex::AnyAsciiOrWords(data) if data.mask == [0, 0] => {
                push_decoded_slice_set(&data.words, out);
            }
            CompiledRegex::Full(data) => {
                collect_decoded_regex_hir_needles(data.regex.as_str(), out);
            }
            CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_)
            | CompiledRegex::StartsWithOneOf(_) => {}
        },
        _ => {}
    }
}

/// Collects all local required substring needles implied by `shape`, moving existing needles out.
pub(super) fn collect_shape_needles(
    shape: &mut CompiledShape,
    capabilities: ProviderCapabilities,
    out: &mut Vec<RequiredNeedle>,
) {
    let existing = mem::take(&mut shape.required_needles);
    for needle in Vec::from(existing) {
        classify::add_needle(out, needle);
    }
    collect_regex_needles(&shape.matches, out);
    for set in &shape.source_one_of {
        add_nonempty_byte_set_needles_unchecked(set, out);
    }
    if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
        add_nonempty_byte_set_needles_unchecked(set, out);
    }
    for ft in &shape.fact_tests {
        if ft.property == SyntaxProperty::StaticName
            && capabilities.static_name_raw_bytes
                == RawNameNormalization::VerbatimOrBackslashEscaped
        {
            collect_static_name_needles(ft, out);
        } else if ft.property == SyntaxProperty::StringDecoded
            && capabilities.string_decoded_source == StringDecodedSource::LocalSpan
        {
            collect_string_decoded_needles(ft, out);
        } else {
            // Other syntax properties (including alias-resolved StringDecoded or normalized StaticName)
            // do not yield sound raw-byte needles.
        }
    }
}

/// Active frame for iterative post-order needle lifting over a `CompiledShape` subtree.
struct LiftFrame {
    /// Detached child edges of the current shape.
    edges: Box<[CompiledEdge]>,
    /// Index of the next child edge to visit.
    cursor: usize,
    /// Accumulated local needles for the current shape.
    local: Vec<RequiredNeedle>,
    /// Raised if this shape's needles should be lifted into its parent's local list.
    lift_to_parent: Flag,
}

/// Stores `local` on `target.required_needles` without lifting into a parent list.
fn store_shape_needles(target: &mut CompiledShape, local: Vec<RequiredNeedle>) {
    target.required_needles = local.into_boxed_slice();
}

/// Stores `local` on `target.required_needles` and lifts its needles into `parent_local`.
fn store_and_lift_needles(
    target: &mut CompiledShape,
    local: Vec<RequiredNeedle>,
    parent_local: &mut Vec<RequiredNeedle>,
) {
    target.required_needles = local.into_boxed_slice();
    for needle in &target.required_needles {
        classify::add_needle_ref(parent_local, needle);
    }
}

/// Collects local required needles for a single `shape` into a fresh buffer.
fn collect_child_needles(
    shape: &mut CompiledShape,
    capabilities: ProviderCapabilities,
) -> Vec<RequiredNeedle> {
    let mut local = Vec::new();
    collect_shape_needles(shape, capabilities, &mut local);
    local
}

/// Iteratively populates `shape.required_needles` and lifts positive subtree needles into `out`.
pub(super) fn lift_needles(
    root: &mut CompiledShape,
    capabilities: ProviderCapabilities,
    out: &mut Vec<RequiredNeedle>,
) {
    let root_local = collect_child_needles(root, capabilities);
    let root_edges = mem::take(&mut root.edges);
    let mut stack = vec![LiftFrame {
        edges: root_edges,
        cursor: 0,
        local: root_local,
        lift_to_parent: Flag::Raised,
    }];
    while let Some(top) = stack.last_mut() {
        let edge_idx = top.cursor;
        if let Some(edge) = top.edges.get_mut(edge_idx) {
            top.cursor += 1;
            let lift_child = if classify::pos_seal(edge.seal) == Flag::Raised
                && matches!(
                    edge.navigation,
                    Navigation::Child | Navigation::Field(_) | Navigation::Descendant
                ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let child_local = collect_child_needles(&mut edge.target, capabilities);
            let child_edges = mem::take(&mut edge.target.edges);
            stack.push(LiftFrame {
                edges: child_edges,
                cursor: 0,
                local: child_local,
                lift_to_parent: lift_child,
            });
        } else {
            let Some(frame) = stack.pop() else {
                break;
            };
            if let Some(parent) = stack.last_mut() {
                if let Some(owner_idx) = parent.cursor.checked_sub(1)
                    && let Some(owner_edge) = parent.edges.get_mut(owner_idx)
                {
                    owner_edge.target.edges = frame.edges;
                    if frame.lift_to_parent == Flag::Raised {
                        store_and_lift_needles(
                            &mut owner_edge.target,
                            frame.local,
                            &mut parent.local,
                        );
                    } else {
                        store_shape_needles(&mut owner_edge.target, frame.local);
                    }
                }
            } else {
                root.edges = frame.edges;
                store_and_lift_needles(root, frame.local, out);
            }
        }
    }
}
