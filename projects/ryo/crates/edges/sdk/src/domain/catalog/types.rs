//! Public catalog and linked-language inspection vocabulary for SDK callers.

use core::fmt::{Display, Formatter, Result as FmtResult};
use ryo_language::author::types::FilePath;
use ryo_language::connection::types::LanguageBuild;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_table::table::types::ColumnName;

/// Owned UTF-8 descriptive text carried on catalog inspection entries.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CatalogText(pub String);

impl From<String> for CatalogText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for CatalogText {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for CatalogText {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for CatalogText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Identity and build string of one linked language provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedLanguage {
    /// Registered language name.
    pub name: LanguageName,
    /// Provider build/version string.
    pub build: LanguageBuild,
}

/// Ordered list of linked languages registered in a bundle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkedLanguages(pub Vec<LinkedLanguage>);

/// One directory skipped during repository walks and the linked languages that declare it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageSkip {
    /// Directory name skipped beneath any repository root.
    pub directory: FilePath,
    /// Linked languages declaring this skip in registration order.
    pub languages: Vec<LanguageName>,
}

/// Directories skipped during repository walks across the linked languages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanguageSkips(pub Vec<LanguageSkip>);

/// One-line catalog summary of a built-in relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationSummary {
    /// Relation name accepted in RyoQL `from` clauses.
    pub name: RelationName,
    /// One-sentence summary of what the relation holds.
    pub summary: CatalogText,
}

/// Ordered catalog list of built-in relation summaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelationSummaries(pub Vec<RelationSummary>);

/// Description of one column of a catalog relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnDescription {
    /// Column name as written in queries.
    pub name: ColumnName,
    /// Storage kind label (`node`, `name`, `file`, `span`, `number`, `flag`).
    pub kind: CatalogText,
    /// Closed vocabulary words when the column holds a closed vocabulary; empty otherwise.
    pub words: Vec<CatalogText>,
}

/// Whether a linked language populates a relation or declines it with an absence reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelationReading {
    /// The linked language populates this relation.
    Reads,
    /// The linked language does not populate this relation, with its documented cause.
    DoesNotRead {
        /// Stable absence cause label.
        reason: CatalogText,
    },
}

/// What one linked language reports for a catalog relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageReading {
    /// Linked language name.
    pub name: LanguageName,
    /// Whether this language reads the relation or why it declines.
    pub reading: RelationReading,
    /// Unknown reason labels this language can emit during walks.
    pub unknowns: Vec<CatalogText>,
}

/// Full catalog description of one built-in relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationDescription {
    /// Relation name accepted in RyoQL `from` clauses.
    pub name: RelationName,
    /// One-sentence summary of what the relation holds.
    pub summary: CatalogText,
    /// Declared columns in schema order.
    pub columns: Vec<ColumnDescription>,
    /// Per-language coverage answers; empty for engine-supplied relations.
    pub languages: Vec<LanguageReading>,
}

/// One-line catalog summary of a query operator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorSummary {
    /// Canonical operator spelling in RyoQL.
    pub name: CatalogText,
    /// One-sentence summary of what the operator does.
    pub summary: CatalogText,
}

/// Ordered catalog list of query operator summaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OperatorSummaries(pub Vec<OperatorSummary>);

/// Whether an operator field is required or optional.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldRequirement {
    /// Must be supplied in every call to the operator.
    Required,
    /// May be omitted.
    Optional,
}

/// Description of one named field accepted by a query operator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorField {
    /// Field name as written in a call.
    pub name: CatalogText,
    /// Whether the field is required or optional.
    pub requirement: FieldRequirement,
    /// Human-readable description of the field.
    pub summary: CatalogText,
}

/// Full catalog description of one query operator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorDescription {
    /// Canonical operator spelling in RyoQL.
    pub name: CatalogText,
    /// Summary of what the operator computes.
    pub summary: CatalogText,
    /// Named fields accepted by the operator.
    pub fields: Vec<OperatorField>,
    /// Supplementary usage notes.
    pub notes: Vec<CatalogText>,
    /// Worked RyoQL example query.
    pub example: CatalogText,
}

/// One production rule of the RyoQL grammar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrammarProduction {
    /// Grammar production name.
    pub name: CatalogText,
    /// Syntactic form of the production.
    pub form: CatalogText,
    /// Example text matching the production.
    pub example: CatalogText,
}

/// Ordered list of RyoQL grammar productions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GrammarProductions(pub Vec<GrammarProduction>);

/// Outcome of looking up one built-in catalog relation by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelationLookup {
    /// The relation is defined in the catalog.
    Found(RelationDescription),
    /// No built-in relation has the requested name.
    Unknown,
}

/// Outcome of looking up one query operator by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OperatorLookup {
    /// The operator is defined in the catalog.
    Found(OperatorDescription),
    /// No query operator has the requested name.
    Unknown,
}

/// Borrowed static UTF-8 text carried on compiled catalog documentation tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StaticCatalogText(pub(crate) &'static str);

/// Static label source for a documented operator argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CatalogFieldLabel {
    /// Hyphenated two-part argument name joined with `-`.
    Joined {
        /// Leading segment before `-`.
        head: StaticCatalogText,
        /// Trailing segment after `-`.
        tail: StaticCatalogText,
    },
    /// Static literal label.
    Literal(StaticCatalogText),
}

/// Static field documentation row stored in `lint::constants::OPERATOR_SPECS`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CatalogFieldSpec {
    /// Field name as written in a call.
    pub(crate) label: CatalogFieldLabel,
    /// Human-readable description of the field.
    pub(crate) detail: StaticCatalogText,
    /// Whether the field is required or optional.
    pub(crate) status: FieldRequirement,
}

impl CatalogFieldSpec {
    /// Document a required argument with a single-part name.
    pub(crate) const fn required(name: StaticCatalogText, detail: StaticCatalogText) -> Self {
        Self {
            label: CatalogFieldLabel::Literal(name),
            detail,
            status: FieldRequirement::Required,
        }
    }

    /// Document an optional argument with a single-part name.
    pub(crate) const fn optional(name: StaticCatalogText, detail: StaticCatalogText) -> Self {
        Self {
            status: FieldRequirement::Optional,
            ..Self::required(name, detail)
        }
    }

    /// Document a required argument whose two name segments are joined by a hyphen.
    pub(crate) const fn joined(
        head: StaticCatalogText,
        tail: StaticCatalogText,
        detail: StaticCatalogText,
    ) -> Self {
        Self {
            label: CatalogFieldLabel::Joined { head, tail },
            detail,
            status: FieldRequirement::Required,
        }
    }
}

/// Static documentation entry for one query operator.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CatalogOperatorSpec {
    /// Operator enum key.
    pub(crate) operator: OperatorName,
    /// Canonical operator spelling in RyoQL.
    pub(crate) name: StaticCatalogText,
    /// Summary of what the operator computes.
    pub(crate) summary: StaticCatalogText,
    /// Named fields accepted by the operator.
    pub(crate) fields: &'static [CatalogFieldSpec],
    /// Supplementary usage notes.
    pub(crate) notes: &'static [StaticCatalogText],
    /// Worked RyoQL example query.
    pub(crate) example: StaticCatalogText,
}
