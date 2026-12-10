//! Construction and inspection helpers for [`super::types::PartialRelation`],
//! [`super::types::PartialRead`], and [`super::types::FileAnswers`].

use super::types::{FileAnswers, PartialRead, PartialRelation};
use crate::scan::errors::PartialCause;
use ryo_relations::{Missing, Relation, RelationName};
use ryo_table::Tables;

impl PartialRelation {
    /// Returns the underlying catalog relation when this is a catalog partial.
    #[must_use = "Inspect the returned catalog relation if present."]
    pub(crate) fn catalog_relation(&self) -> Option<Relation> {
        match *self {
            Self::Catalog(rel) => Some(rel),
            Self::Named(_) => None,
        }
    }

    /// Returns the underlying relation name when this is a named partial.
    #[must_use = "Inspect the returned relation name if present."]
    pub(crate) fn named_relation(&self) -> Option<&RelationName> {
        match self {
            Self::Catalog(_) => None,
            Self::Named(name) => Some(name),
        }
    }
}

impl PartialRead {
    /// Constructs a catalog [`PartialRead`].
    #[must_use = "Record the PartialRead in the file cache or rule answer."]
    pub(crate) fn catalog(relation: Relation, cause: PartialCause, lacking: Missing) -> Self {
        Self {
            relation: relation.into(),
            cause,
            lacking,
        }
    }

    /// Constructs a named [`PartialRead`].
    #[must_use = "Record the PartialRead in the named read result."]
    pub(crate) fn named(name: RelationName, cause: PartialCause, lacking: Missing) -> Self {
        Self {
            relation: name.into(),
            cause,
            lacking,
        }
    }

    /// Returns the catalog relation if this partial read refers to one.
    #[must_use = "Check the returned catalog relation against plan inputs."]
    pub(crate) fn catalog_relation(&self) -> Option<Relation> {
        self.relation.catalog_relation()
    }

    /// Returns the named relation if this partial read refers to one.
    #[must_use = "Check the returned named relation against plan inputs."]
    pub(crate) fn named_relation(&self) -> Option<&RelationName> {
        self.relation.named_relation()
    }
}

impl<S> FileAnswers<S>
where
    S: Tables,
{
    /// Clears previously recorded rule outcomes while retaining vector capacity across files.
    pub fn clear(&mut self) {
        self.rules.clear();
    }
}
