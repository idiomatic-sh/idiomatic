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

impl core::ops::Deref for PreRefusedRules {
    type Target = HashMap<RuleOrdinal, RuleRefusal>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PreRefusedRules {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<HashMap<RuleOrdinal, RuleRefusal>> for PreRefusedRules {
    fn from(value: HashMap<RuleOrdinal, RuleRefusal>) -> Self {
        Self(value)
    }
}

impl IntoIterator for PreRefusedRules {
    type Item = (RuleOrdinal, RuleRefusal);
    type IntoIter = std::collections::hash_map::IntoIter<RuleOrdinal, RuleRefusal>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PreRefusedRules {
    type Item = (&'a RuleOrdinal, &'a RuleRefusal);
    type IntoIter = std::collections::hash_map::Iter<'a, RuleOrdinal, RuleRefusal>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut PreRefusedRules {
    type Item = (&'a RuleOrdinal, &'a mut RuleRefusal);
    type IntoIter = std::collections::hash_map::IterMut<'a, RuleOrdinal, RuleRefusal>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<(RuleOrdinal, RuleRefusal)> for PreRefusedRules {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (RuleOrdinal, RuleRefusal)>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<(RuleOrdinal, RuleRefusal)> for PreRefusedRules {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (RuleOrdinal, RuleRefusal)>,
    {
        self.0.extend(iter);
    }
}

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
