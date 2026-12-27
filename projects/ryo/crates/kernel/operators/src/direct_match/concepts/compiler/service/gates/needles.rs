//! Required substring needle extraction and upward lifting for `CompiledShape` gates.

mod facts;

use self::facts::FactNeedleScratch;
use super::super::super::constants::WORD_SHIFT;
use super::super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledNeedle, CompiledRegex, OpSpellingFilter, RequiredNeedle,
};
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::Navigation;
use ryo_relations::description::types::ProviderCapabilities;
use std::mem;

/// Retained capacity cap for the reusable compiled-needle scratch vector.
const MAX_SCRATCH_NEEDLES: usize = 16;
/// Retained capacity cap for the reusable active local-needle buffer.
const MAX_LOCAL_POOL: usize = 16;

/// Active frame for iterative post-order needle lifting over a `CompiledShape` subtree.
struct LiftFrame {
    /// Detached child edges of the current shape.
    edges: Box<[CompiledEdge]>,
    /// Index of the next child edge to visit.
    cursor: usize,
    /// Isolated accumulated local needles for this shape.
    local: Vec<RequiredNeedle>,
    /// Raised if this shape's needles should be lifted into its parent's local list.
    lift_to_parent: Flag,
}

impl LiftFrame {
    /// Lifts every required needle from a completed positive child into `self.local`.
    fn lift_from(&mut self, child_needles: &[RequiredNeedle]) {
        for needle in child_needles {
            classify::add_needle_ref(&mut self.local, needle);
        }
    }

    /// Consumes this completed frame, returning its detached edges and finalized needle box.
    fn finish(self) -> (Box<[CompiledEdge]>, Box<[RequiredNeedle]>) {
        (self.edges, self.local.into_boxed_slice())
    }
}

/// Reusable iterative post-order needle collector and lifter for `CompiledShape` trees.
pub(super) struct NeedleLifter {
    /// Provider language capabilities governing raw-byte fact needle soundness.
    capabilities: ProviderCapabilities,
    /// Reusable buffer for building bounded disjunction needle slices.
    scratch: Vec<CompiledNeedle>,
    /// Reusable scratch buffers for fact-test needle extraction.
    fact_scratch: FactNeedleScratch,
    /// Active isolated local-needle buffer populated by `collect_shape_local`.
    active_local: Vec<RequiredNeedle>,
}

impl NeedleLifter {
    /// Creates a reusable `NeedleLifter` for the given provider capabilities.
    pub(super) fn new(capabilities: ProviderCapabilities) -> Self {
        Self {
            capabilities,
            scratch: Vec::with_capacity(8),
            fact_scratch: FactNeedleScratch::with_capacity(),
            active_local: Vec::with_capacity(8),
        }
    }

    /// Appends a disjunction needle group for `alts` (`1..=6` non-empty entries) into `self.local_pool`.
    fn add_byte_set(&mut self, alts: &[Box<[u8]>]) -> Flag {
        if alts.len() > 6 {
            return Flag::Lowered;
        }
        self.scratch.clear();
        self.scratch.shrink_to(MAX_SCRATCH_NEEDLES);
        for alt in alts {
            if alt.is_empty() {
                return Flag::Lowered;
            }
            let needle = match alt.as_ref() {
                [] => CompiledNeedle::Empty,
                [single] => CompiledNeedle::Byte(*single),
                slice => CompiledNeedle::from(Box::<[u8]>::from(slice)),
            };
            self.scratch.push(needle);
        }
        if !self.scratch.is_empty() {
            let boxed: Box<[CompiledNeedle]> = self.scratch.drain(..).collect();
            classify::add_needle(&mut self.active_local, RequiredNeedle::AnyOf(boxed));
        }
        Flag::Raised
    }

    /// Expands a small ASCII bitmask (`1..=max_bits` set bits) into single-byte needles in `self.active_local`.
    fn add_mask_bytes(&mut self, mask: [u64; 2], max_bits: u32) {
        let c0 = mask[0].count_ones();
        let c1 = mask[1].count_ones();
        let total = c0 + c1;
        if total == 0 || total > max_bits {
            return;
        }
        self.scratch.clear();
        self.scratch.shrink_to(MAX_SCRATCH_NEEDLES);
        let mut bits0 = mask[0];
        for _ in 0..c0 {
            let bit = bits0.trailing_zeros();
            bits0 &= bits0 - 1;
            if let Ok(byte) = u8::try_from(bit) {
                self.scratch.push(CompiledNeedle::Byte(byte));
            }
        }
        let mut bits1 = mask[1];
        for _ in 0..c1 {
            let bit = bits1.trailing_zeros();
            bits1 &= bits1 - 1;
            let raw = (1_usize << usize::from(WORD_SHIFT)) | usize::try_from(bit).unwrap_or(0);
            if let Ok(byte) = u8::try_from(raw) {
                self.scratch.push(CompiledNeedle::Byte(byte));
            }
        }
        let boxed: Box<[CompiledNeedle]> = self.scratch.drain(..).collect();
        classify::add_needle(&mut self.active_local, RequiredNeedle::AnyOf(boxed));
    }

    /// Collects all local required needles implied by `shape` into `self.active_local`.
    fn collect_shape_local(&mut self, shape: &mut CompiledShape) {
        self.active_local.clear();
        self.active_local.shrink_to(MAX_LOCAL_POOL);
        let existing = mem::take(&mut shape.required_needles);
        for needle in Vec::from(existing) {
            classify::add_needle(&mut self.active_local, needle);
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
                        &mut self.active_local,
                        RequiredNeedle::AnyOf(Box::new([needle])),
                    );
                }
                CompiledRegex::ExactOneOf(alts) => match self.add_byte_set(alts) {
                    Flag::Raised | Flag::Lowered => {}
                },
                CompiledRegex::SingleByteClass(mask) => self.add_mask_bytes(*mask, 4),
                CompiledRegex::PrefixAsciiClass(data) => {
                    if !data.prefix.is_empty() {
                        let needle = match data.prefix.as_ref() {
                            [] => CompiledNeedle::Empty,
                            [single] => CompiledNeedle::Byte(*single),
                            slice => CompiledNeedle::from(Box::<[u8]>::from(slice)),
                        };
                        classify::add_needle(
                            &mut self.active_local,
                            RequiredNeedle::AnyOf(Box::new([needle])),
                        );
                    } else if data.min_rep > 0 {
                        self.add_mask_bytes(data.class, 4);
                    } else {
                        // Empty prefix with zero minimum repetition implies no required needle.
                    }
                }
                CompiledRegex::AnyAsciiOrWords(data) => {
                    if data.words.is_empty() {
                        self.add_mask_bytes(data.mask, 4);
                    }
                }
                CompiledRegex::StartsWithOneOf(data) => {
                    if self.add_byte_set(&data.prefixes) == Flag::Lowered
                        && data.has_first_byte == Flag::Raised
                    {
                        self.add_mask_bytes(data.first_byte, 2);
                    }
                }
                CompiledRegex::Full(data) => {
                    if data.has_first_byte == Flag::Raised {
                        self.add_mask_bytes(data.first_byte, 2);
                    }
                }
                CompiledRegex::StartsWith(_) | CompiledRegex::EndsWith(_) => {}
            }
        }
        for set in &shape.source_one_of {
            match self.add_byte_set(set) {
                Flag::Raised | Flag::Lowered => {}
            }
        }
        if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
            match self.add_byte_set(set) {
                Flag::Raised | Flag::Lowered => {}
            }
        }
        self.fact_scratch.collect_fact_tests(
            &shape.fact_tests,
            self.capabilities,
            &mut self.active_local,
        );
    }

    /// Populates `required_needles` on every shape in `root`'s tree and lifts positive subtree needles.
    pub(super) fn lift_root(&mut self, root: &mut CompiledShape) {
        self.collect_shape_local(root);
        let root_local = mem::take(&mut self.active_local);
        let root_edges = mem::take(&mut root.edges);
        let mut stack = Vec::with_capacity(16);
        stack.push(LiftFrame {
            edges: root_edges,
            cursor: 0,
            local: root_local,
            lift_to_parent: Flag::Lowered,
        });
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
                self.collect_shape_local(&mut edge.target);
                let child_local = mem::take(&mut self.active_local);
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
                let lift_to_parent = frame.lift_to_parent;
                let (frame_edges, child_needles) = frame.finish();
                if let Some(parent) = stack.last_mut() {
                    if let Some(owner_idx) = parent.cursor.checked_sub(1)
                        && owner_idx < parent.edges.len()
                    {
                        if lift_to_parent == Flag::Raised {
                            parent.lift_from(&child_needles);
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
}
