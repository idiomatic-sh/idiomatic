//! Compile sibling predicates for probed syntax joins.
use super::schema::SiblingPredicates;
use super::schema::SiblingSide;
use crate::operator_catalog::types::{AntijoinArguments, AxisArguments};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::types::ExistentialCheck;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{AntijoinRegPair, CheckPolarity, PrefixReg};
use crate::prepare::types::{BoundGraph, BoundNode};
use ryo_table::table::schema::Shape;

/// Lower cross-source comparisons to a structural sibling check.
pub trait PrefixProbesServicePort {
    /// Reject comparisons that allow a child to witness its own existence.
    fn bind_sibling(
        &self,
        kept: SiblingSide<'_>,
        probed: SiblingSide<'_>,
        cross: SiblingPredicates<'_>,
    ) -> Lowering<ExistentialCheck>;
    /// Convert a linear `rhs` chain rooted at `anchor` into an [`ExistentialCheck`] (`0..=3` hops).
    fn chain_to_existential_check(
        &self,
        rhs: &ChainState,
        anchor: PrefixReg,
        host: PrefixReg,
        polarity: CheckPolarity,
    ) -> Lowering<ExistentialCheck>;
    /// Extract the single joined `(host, rhs)` register pair from an antijoin's key columns.
    fn resolve_antijoin_pair(
        &self,
        left: &ChainState,
        right: &ChainState,
        left_shape: &Shape,
        right_shape: &Shape,
        args: &AntijoinArguments,
    ) -> Lowering<AntijoinRegPair>;
    /// Compile one `Antijoin` step by attaching `right` as an [`ExistentialCheck`] (`NotExists`) on `left`.
    fn compile_antijoin(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AntijoinArguments,
        chains: Chains<'_>,
    ) -> Lowering<ChainState>;
    /// Compile one `Axis` step on top of a [`ChainState`] and native `Edges` + domain check.
    fn compile_axis(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AxisArguments,
        chains: Chains<'_>,
    ) -> Lowering<ChainState>;
}
