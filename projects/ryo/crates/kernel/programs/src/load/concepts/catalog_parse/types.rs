//! Intermediate records produced while parsing rule packs and module catalogs.

use crate::load::errors::RuleRefusal;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::types::PackPrograms;
use std::collections::HashMap;

/// Refusals determined before lowering, keyed by original rule ordinal.
#[repr(transparent)]
#[derive(Clone, Debug, Default)]
pub struct PreRefusedRules(pub HashMap<RuleOrdinal, RuleRefusal>);

/// Metadata retained for each rule in original request order across parse and lowering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleOrderEntry {
    /// Original load ordinal.
    pub ordinal: RuleOrdinal,
    /// Reported or observed-only role.
    pub role: RuleRole,
}

/// Intermediate result of parsing all compatible catalog packs in a load.
#[derive(Debug)]
pub struct ParsedLoad {
    /// Packs ready for lowering, one per compatible module catalog.
    pub packs: Vec<PackPrograms>,
    /// Refusals determined before lowering, keyed by original ordinal.
    pub pre_refused: PreRefusedRules,
    /// Original request order of all input rules.
    pub order: Vec<RuleOrderEntry>,
}
