//! Required substring needle extraction and upward lifting for `CompiledShape` gates.

use super::{classify, gates_needles_facts};
use crate::direct_match::concepts::compiler_screening::types::{ByteVec, LiftFrame, NeedleLifter};
use crate::direct_match::concepts::compiler_shape::types::{FirstByteMask, WordSlice};
use crate::direct_match::concepts::program_ir::schema::CompiledShape;
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledNeedle, CompiledRegex, OpSpellingFilter, RequiredNeedle,
};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::Navigation;
use ryo_relations::description::types::ProviderCapabilities;
use std::mem;

/// Retained capacity cap for the reusable compiled-needle scratch vector.
const MAX_SCRATCH_NEEDLES: usize = 16;
/// Retained capacity cap for the reusable active local-needle buffer.
const MAX_LOCAL_POOL: usize = 16;

/// Appends a disjunction needle group for `alts` (`1..=6` non-empty entries) into `lifter.active_local`.
fn add_byte_set(mut lifter: NeedleLifter, alts: WordSlice<'_>) -> NeedleLifter {
    if alts.0.len() > 6 {
        lifter.last_added = Flag::Lowered;
        return lifter;
    }
    lifter.scratch.clear();
    lifter.scratch.shrink_to(MAX_SCRATCH_NEEDLES);
    for alt in alts.0 {
        if alt.is_empty() {
            lifter.last_added = Flag::Lowered;
            return lifter;
        }
        let needle = match alt.as_ref() {
            [] => CompiledNeedle::Empty,
            [single] => CompiledNeedle::Byte(*single),
            slice => CompiledNeedle::from(Box::<[u8]>::from(slice)),
        };
        lifter.scratch.push(needle);
    }
    if !lifter.scratch.is_empty() {
        let boxed: Box<[CompiledNeedle]> = lifter.scratch.drain(..).collect();
        classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(boxed));
    }
    lifter.last_added = Flag::Raised;
    lifter
}

/// Expands a small ASCII bitmask (`1..=max_bits` set bits) into single-byte needles in `lifter.active_local`.
fn add_mask_bytes(mut lifter: NeedleLifter, mask: FirstByteMask, max_bits: Count) -> NeedleLifter {
    let Ok(total_count) = usize::try_from(mask.0[0].count_ones() + mask.0[1].count_ones()) else {
        return lifter;
    };
    if total_count == 0 || total_count > max_bits.0 {
        return lifter;
    }
    lifter.scratch.clear();
    lifter.scratch.shrink_to(MAX_SCRATCH_NEEDLES);
    for bit in 0_u8..64_u8 {
        if (mask.0[0] & (1_u64 << bit)) != 0 {
            lifter.scratch.push(CompiledNeedle::Byte(bit));
        }
    }
    for bit in 0_u8..64_u8 {
        if (mask.0[1] & (1_u64 << bit)) != 0 {
            lifter.scratch.push(CompiledNeedle::Byte(bit | 64_u8));
        }
    }
    let boxed: Box<[CompiledNeedle]> = lifter.scratch.drain(..).collect();
    classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(boxed));
    lifter
}

/// Collects all local required needles implied by `shape` and `existing` into `lifter.active_local`.
fn collect_shape_local(
    mut lifter: NeedleLifter,
    shape: &CompiledShape,
    existing: Box<[RequiredNeedle]>,
) -> NeedleLifter {
    lifter.active_local.clear();
    lifter.active_local.shrink_to(MAX_LOCAL_POOL);
    for needle in Vec::from(existing) {
        classify::add_needle(&mut lifter.active_local, needle);
    }
    for re in &shape.matches {
        match re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix)
                if !prefix.is_empty() =>
            {
                let needle = match prefix.as_ref() {
                    [] => CompiledNeedle::Empty,
                    [single] => CompiledNeedle::Byte(*single),
                    slice => CompiledNeedle::from(Box::<[u8]>::from(slice)),
                };
                classify::add_needle(
                    &mut lifter.active_local,
                    RequiredNeedle::AnyOf(Box::new([needle])),
                );
            }
            CompiledRegex::ExactOneOf(alts) => {
                lifter = add_byte_set(lifter, WordSlice(alts));
            }
            CompiledRegex::SingleByteClass(mask) => {
                lifter = add_mask_bytes(lifter, FirstByteMask(*mask), Count(4));
            }
            CompiledRegex::PrefixAsciiClass(data) => {
                if !data.prefix.is_empty() {
                    let needle = match data.prefix.as_ref() {
                        [] => CompiledNeedle::Empty,
                        [single] => CompiledNeedle::Byte(*single),
                        slice => CompiledNeedle::from(Box::<[u8]>::from(slice)),
                    };
                    classify::add_needle(
                        &mut lifter.active_local,
                        RequiredNeedle::AnyOf(Box::new([needle])),
                    );
                } else if data.min_rep > 0 {
                    lifter = add_mask_bytes(lifter, FirstByteMask(data.class), Count(4));
                } else {
                    // Empty prefix with zero minimum repetition implies no required needle.
                }
            }
            CompiledRegex::AnyAsciiOrWords(data) => {
                if data.words.is_empty() {
                    lifter = add_mask_bytes(lifter, FirstByteMask(data.mask), Count(4));
                }
            }
            CompiledRegex::StartsWithOneOf(data) => {
                lifter = add_byte_set(lifter, WordSlice(&data.prefixes));
                if lifter.last_added == Flag::Lowered && data.has_first_byte == Flag::Raised {
                    lifter = add_mask_bytes(lifter, FirstByteMask(data.first_byte), Count(2));
                }
            }
            CompiledRegex::Full(data) => {
                if data.has_first_byte == Flag::Raised {
                    lifter = add_mask_bytes(lifter, FirstByteMask(data.first_byte), Count(2));
                }
            }
            CompiledRegex::StartsWith(_) | CompiledRegex::EndsWith(_) => {}
        }
    }
    for set in &shape.source_one_of {
        lifter = add_byte_set(lifter, WordSlice(set));
    }
    if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
        lifter = add_byte_set(lifter, WordSlice(set));
    }
    gates_needles_facts::collect_fact_tests(lifter, &shape.fact_tests)
}

/// Lifts every required needle from a completed positive child into `parent_local`.
fn lift_child_needles(
    mut parent_local: Vec<RequiredNeedle>,
    child_needles: &[RequiredNeedle],
) -> Vec<RequiredNeedle> {
    for needle in child_needles {
        classify::add_needle_ref(&mut parent_local, needle);
    }
    parent_local
}

/// Populates `required_needles` on every shape in `root`'s tree and lifts positive subtree needles.
pub(super) fn lift_root_needles(root: &mut CompiledShape, capabilities: ProviderCapabilities) {
    let mut lifter = NeedleLifter {
        capabilities,
        scratch: Vec::with_capacity(8),
        active_local: Vec::with_capacity(8),
        fact_alts: Vec::with_capacity(8),
        fact_rares: ByteVec(Vec::with_capacity(8)),
        fact_hir_needles: Vec::with_capacity(8),
        last_added: Flag::Lowered,
    };
    let root_existing = mem::take(&mut root.required_needles);
    lifter = collect_shape_local(lifter, root, root_existing);
    let root_local = mem::take(&mut lifter.active_local);
    let root_edges = mem::take(&mut root.edges);
    let mut stack = Vec::with_capacity(16);
    stack.push(LiftFrame {
        edges: root_edges,
        cursor: Count(0),
        local: root_local,
        lift_to_parent: Flag::Lowered,
    });
    while let Some(top) = stack.last_mut() {
        let edge_idx = top.cursor.0;
        if let Some(edge) = top.edges.get_mut(edge_idx) {
            top.cursor.0 += 1;
            let lift_child = if classify::pos_seal(edge.seal) == Flag::Raised
                && matches!(
                    edge.navigation,
                    Navigation::Child | Navigation::Field(_) | Navigation::Descendant
                ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let child_existing = mem::take(&mut edge.target.required_needles);
            lifter = collect_shape_local(lifter, &edge.target, child_existing);
            let child_local = mem::take(&mut lifter.active_local);
            let child_edges = mem::take(&mut edge.target.edges);
            stack.push(LiftFrame {
                edges: child_edges,
                cursor: Count(0),
                local: child_local,
                lift_to_parent: lift_child,
            });
        } else {
            let Some(frame) = stack.pop() else {
                break;
            };
            let lift_to_parent = frame.lift_to_parent;
            let frame_edges = frame.edges;
            let child_needles: Box<[RequiredNeedle]> = Box::from(frame.local);
            if let Some(parent) = stack.last_mut() {
                if let Some(owner_idx) = parent.cursor.0.checked_sub(1)
                    && owner_idx < parent.edges.len()
                {
                    if lift_to_parent == Flag::Raised {
                        let taken = mem::take(&mut parent.local);
                        parent.local = lift_child_needles(taken, &child_needles);
                    }
                    if let Some(owner_edge) = parent.edges.get_mut(owner_idx) {
                        owner_edge.target.edges = frame_edges;
                        owner_edge.target.required_needles = child_needles;
                    }
                }
            } else {
                root.edges = frame_edges;
                root.required_needles = child_needles;
            }
        }
    }
}
