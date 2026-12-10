//! Intermediate records produced while parsing rule packs and module catalogs.

use crate::load::types::RuleRefusal;
use ryo_operators::RuleOrdinal;
use ryo_plan::{PackPrograms, RuleRole};
use ryo_table::Count;
use std::collections::HashMap;

/// Metadata retained for each rule in original request order across parse and lowering.
pub(crate) struct RuleOrderEntry {
    /// Original load ordinal.
    pub ordinal: RuleOrdinal,
    /// Reported or observed-only role.
    pub role: RuleRole,
}

/// Intermediate result of parsing all compatible catalog packs in a load.
pub(crate) struct ParsedLoad {
    /// Packs ready for lowering, one per compatible module catalog.
    pub packs: Vec<PackPrograms>,
    /// Refusals determined before lowering, keyed by original ordinal.
    pub pre_refused: HashMap<RuleOrdinal, RuleRefusal>,
    /// Original request order of all input rules.
    pub order: Vec<RuleOrderEntry>,
    /// Number of rules successfully parsed into a program.
    pub parsed_count: Count,
}
