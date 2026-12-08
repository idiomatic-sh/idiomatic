//! Intermediate assembly payload handed to [`crate::load::service::programs`].

use crate::load::types::{LoadEntry, RefusedRule};
use ryo_plan::Plan;
use ryo_symbols::{FrozenDictionary, TextId};

/// Assembled outputs ready to hand to [`crate::load::service::programs`].
pub(crate) struct AssembledLoad {
    /// Frozen load dictionary retaining the seed and single-rule words.
    pub symbols: FrozenDictionary,
    /// Reserved empty-spelling NULL identity.
    pub absent: TextId,
    /// Lowered catalog plans.
    pub catalogs: Vec<Plan>,
    /// Ordered load entries for reported rules.
    pub entries: Vec<LoadEntry>,
    /// Ordered refusals for reported rules.
    pub refused: Vec<RefusedRule>,
}
