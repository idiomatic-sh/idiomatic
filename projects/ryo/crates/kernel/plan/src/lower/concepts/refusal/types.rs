//! Refusal payloads shared between [`crate::lower::errors`] and [`crate::lower::types`].

use ryo_relations::description::types::{KindWord, LanguageName};

/// An observing rule's pack refusal containing one line per refused rule in recording order.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct UnplannedPack {
    /// Refusal lines in recording order.
    pub lines: Vec<UnplannedLine>,
}

/// One refusal line inside an [`UnplannedPack`].
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct UnplannedLine {
    /// Pack alias (`query` or `producer {i}`).
    pub alias: PackAlias,
    /// Why lowering refused this rule.
    pub reason: PlanLoweringError,
}

/// A rule's alias within an observing pack refusal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PackAlias(String);

impl From<String> for PackAlias {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<PackAlias> for String {
    fn from(value: PackAlias) -> Self {
        value.0
    }
}

impl AsRef<str> for PackAlias {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A syntax kind word not named by any linked language vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownKind {
    /// The unrecognized kind word.
    pub word: KindWord,
    /// The languages whose vocabularies were checked.
    pub languages: Vec<LanguageName>,
}

/// Why lowering refused a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanLoweringError {
    /// A parameter no caller supplied.
    NotGiven(WrittenText),
    /// An operator argument the operator does not accept.
    OperatorArgument {
        /// The operator name.
        operator: WrittenText,
        /// The rejected argument.
        argument: WrittenText,
    },
    /// A relation argument that names neither a relation nor a step.
    RelationArgument(WrittenText),
    /// An imported fragment absent from the catalog.
    UnknownFragment(WrittenText),
    /// A parameter reference not declared by the document.
    UnknownParameter(WrittenText),
    /// A step reference not defined above the line.
    UnknownStep(WrittenText),
    /// A computed column kept in select without an `as` name.
    UnnamedColumn,
    /// A rule whose query text failed to parse.
    Unread(WrittenText),
}

/// Text as written in a query, quoted in a refusal or validated into a [`crate::lower::types::RuleId`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WrittenText(String);

impl From<String> for WrittenText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<WrittenText> for String {
    fn from(value: WrittenText) -> Self {
        value.0
    }
}

impl AsRef<str> for WrittenText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
