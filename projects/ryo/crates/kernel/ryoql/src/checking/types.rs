//! The types of the `checking` concept: plain data, public fields and derives.
use crate::linking::errors::LinkingError;
use crate::linking::types::ImportTarget;
use crate::query_tokens::types::QuerySourceId;
use std::collections::BTreeMap;

/// The local alias an import is visible under.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImportAlias(pub Box<str>);

/// Imported aliases visible from one source document.
#[derive(Clone, Debug, Default)]
pub struct ImportIndex(pub BTreeMap<ImportAlias, ImportTarget>);

/// Import tables from the caller-selected linker, with errors retained in declaration order.
#[derive(Clone, Debug, Default)]
pub struct ImportGraph {
    /// Resolved targets in the order of the written root imports.
    pub root: Vec<ImportTarget>,
    /// Target lists indexed by the fragment declaring them.
    pub fragments: BTreeMap<QuerySourceId, Vec<ImportTarget>>,
}

/// The selected checker supplies these indexes after validating the import graph.
/// Replacement checkers can construct this result directly and own the same validation duty.
/// There is no implicit empty result when a caller omits checking.
/// The parsed program remains the source of step identities.
///
/// ```compile_fail
/// use ryo_ryoql::checking::types::ImportIndexes;
/// let unchecked = ImportIndexes::default();
/// ```
#[derive(Clone, Debug)]
pub struct ImportIndexes {
    /// Imports visible to root steps.
    pub root: ImportIndex,
    /// Imports visible to each fragment.
    pub fragments: BTreeMap<QuerySourceId, ImportIndex>,
}
/// What the checks of a catalog's fragments answered, made once for the catalog and read by every rule linked over it: a
/// fragment's names, signature, aliases, import targets and import cycles are the same whichever rule imports it.
#[derive(Clone, Debug, Default)]
pub(super) struct FragmentChecks {
    /// Each fragment's imports by alias.
    pub imports: BTreeMap<QuerySourceId, ImportIndex>,
    /// The first fragment, in the catalog's order, whose step names, signature or aliases are refused; the checks after
    /// it were not made.
    pub refused: Option<LinkingError>,
    /// The first fragment, in the catalog's order, that imports a module the bundle does not hold, with why.
    pub target: Option<RefusedImport>,
    /// The import cycle among the fragments, when there is one.
    pub cycle: Option<LinkingError>,
}

/// One missing import and the source whose ordered validation produced it.
#[derive(Clone, Debug)]
pub(super) struct RefusedImport {
    /// The source whose imports were checked.
    pub source: QuerySourceId,
    /// The exact refusal for this source.
    pub error: LinkingError,
}
