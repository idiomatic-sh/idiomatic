//! Inputs to sibling checks and axis domain resolution.
use crate::compare::types::LiteralWord;
use crate::compare::types::Scalar;
use crate::operands::types::Direction;
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixColMap};
use crate::prepare::concepts::prefix::types::AxisPatternDir;
use crate::prepare::concepts::prefix::types::{NodeCheck, PrefixReg, ProbeStep};
use crate::steps::types::RelationInput;
use ryo_tree::tree_read::types::Presence;

/// One side of a comparison between children with the same parent.
#[derive(Clone, Copy, Debug)]
pub struct SiblingSide<'a> {
    /// Register graph for this side.
    pub(crate) chain: &'a ChainState,
    /// Register of the shared parent.
    pub(crate) parent: PrefixReg,
    /// Projection mapping for this source.
    pub(crate) columns: PrefixColMap<'a>,
}

/// Universal axis domain resolution pairing optional merged `Elements` relation with its check.
pub(super) struct UniversalAxisDomain {
    /// Merged `Elements` relation input, if the domain came from `Elements`.
    pub(super) elements_rel: Option<RelationInput>,
    /// Always-true [`NodeCheck`] for the universal domain.
    pub(super) check: NodeCheck,
}

/// Resolved axis domain check alongside any RHS text buckets requiring span validation.
pub(super) struct ResolvedAxisDomain {
    /// Domain admission check.
    pub(super) check: NodeCheck,
    /// Kind words from RHS text-reading domain nodes.
    pub(super) text_kinds: Vec<LiteralWord>,
    /// Field words from RHS field-bucketed text-reading domain nodes.
    pub(super) text_fields: Vec<LiteralWord>,
    /// Whether the RHS domain read unfiltered base text.
    pub(super) all_spans: Presence,
}

/// Index into `rhs.links` consumed by a linear probe step.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProbeLinkIdx(pub(super) usize);

/// One linear probe step selected from `cur` during existential lowering.
pub(super) struct LinearProbeStep {
    /// Link index consumed.
    pub(super) link_idx: ProbeLinkIdx,
    /// Next register reached.
    pub(super) next_reg: PrefixReg,
    /// Runtime probe step.
    pub(super) step: ProbeStep,
}

/// Scalar conjuncts joining the two sides of a sibling probe.
#[derive(Clone, Copy, Debug)]
pub struct SiblingPredicates<'a>(pub(crate) &'a [&'a Scalar]);

/// Map an operator [`Direction`] to a compiled [`AxisPatternDir`].
impl From<Direction> for Option<AxisPatternDir> {
    fn from(dir: Direction) -> Self {
        match dir {
            Direction::Parent => Some(AxisPatternDir::Parent),
            Direction::Child => Some(AxisPatternDir::Child),
            Direction::Ancestor => Some(AxisPatternDir::Ancestor),
            Direction::NearestAncestor => Some(AxisPatternDir::NearestAncestor),
            Direction::NextSibling => Some(AxisPatternDir::NextSibling),
            Direction::PreviousSibling => Some(AxisPatternDir::PreviousSibling),
            Direction::Descendant => Some(AxisPatternDir::Descendant),
            Direction::Deep => None,
        }
    }
}
