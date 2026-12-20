//! Data types for crossing demand proofs.

use crate::partition::types::NodeDemand;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use std::collections::BTreeMap;

/// Keyed node demand proved for a crossing step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyedDemand {
    /// Source column carrying the demanded node key.
    pub column: ColumnNumber,
    /// Over-approximation of demanded node values.
    pub nodes: NodeDemand,
}

/// Whether a select or scalar expression cannot fail dynamically on any row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DemandTotality {
    /// Cannot fail dynamically on a row.
    Total,
    /// May fail or refuse dynamically on a row.
    Partial,
}

/// Proven ancestor domain step per crossing child-edge source step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AncestorDomains(pub BTreeMap<StepNumber, StepNumber>);

/// Proven keyed node domains indexed by crossing input step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyedDomains(pub BTreeMap<StepNumber, KeyedDemand>);

/// Proven reachable node bounds indexed by crossing input step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReachDomains(pub BTreeMap<StepNumber, NodeDemand>);
