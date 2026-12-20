//! The types of the `name_facts` concept: what an import binds and names, and what a decorator names and is handed.
use crate::domain::unresolved_names::types::Unresolved;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::ParameterKind;
use ryo_language::Position;

/// What one alias of an import binds and what it imports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImportedName<'b> {
    /// The name it binds; none for `*`, which binds names no file states.
    pub binding: Option<NameText<'b>>,
    /// The dotted path it imports, the dots of a relative import first.
    pub target: NameText<'b>,
}

/// What a decorator names and the arguments it is called with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Decoration<'b> {
    /// The dotted name it writes or calls; none when it is any other expression.
    pub target: Option<NameText<'b>>,
    /// The text between the parentheses of its call; empty when it calls nothing.
    pub arguments: NameText<'b>,
}

/// What a definition or a parameter is in Python's own words, the `refinement` of its row: `async-method`, `keyword-only`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Refinement(pub &'static str);

/// Where a parameter is in its callable's list, as the `parameter` relation says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParameterPlace {
    /// How it takes its argument.
    pub kind: ParameterKind,
    /// The same in Python's own words.
    pub word: Refinement,
    /// Its place among the parameters, from zero, the markers `/` and `*` not counted.
    pub ordinal: Integer,
    /// The function or lambda whose parameter it is.
    pub callable: Position,
}

/// Inputs selected for this worker at provider construction.
#[derive(Debug)]
pub(super) struct NameFactsInputs<G, Voc> {
    /// Worker-selected spelling operations.
    pub(super) spelling: Voc,
    /// Worker-selected node access.
    pub(super) nodes: G,
}

/// Outcome of reading a class base expression into a dotted-name buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClassBaseOutcome {
    /// The class base resolved to a dotted name written into the buffer.
    Resolved,
    /// The class base could not be resolved to a dotted class name.
    Unresolved(Unresolved),
}

impl From<Option<Unresolved>> for ClassBaseOutcome {
    fn from(value: Option<Unresolved>) -> Self {
        match value {
            Some(reason) => Self::Unresolved(reason),
            None => Self::Resolved,
        }
    }
}

impl From<ClassBaseOutcome> for Option<Unresolved> {
    fn from(value: ClassBaseOutcome) -> Self {
        match value {
            ClassBaseOutcome::Unresolved(reason) => Some(reason),
            ClassBaseOutcome::Resolved => None,
        }
    }
}

/// Outcome of extracting a simple passed argument name behind any leading stars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PassedName<'a> {
    /// The argument passes this simple identifier name.
    Named(NameText<'a>),
    /// The argument is not a simple identifier name.
    NotSimpleName,
}

impl<'a> From<Option<NameText<'a>>> for PassedName<'a> {
    fn from(value: Option<NameText<'a>>) -> Self {
        match value {
            Some(name) => Self::Named(name),
            None => Self::NotSimpleName,
        }
    }
}

impl<'a> From<PassedName<'a>> for Option<NameText<'a>> {
    fn from(value: PassedName<'a>) -> Self {
        match value {
            PassedName::Named(name) => Some(name),
            PassedName::NotSimpleName => None,
        }
    }
}

/// Outcome of classifying a parameter's place in its callable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParameterPlaceMatch {
    /// The node is a parameter at this place.
    Placed(ParameterPlace),
    /// The node is not a parameter of a parameter list.
    NotParameter,
}

impl From<Option<ParameterPlace>> for ParameterPlaceMatch {
    fn from(value: Option<ParameterPlace>) -> Self {
        match value {
            Some(place) => Self::Placed(place),
            None => Self::NotParameter,
        }
    }
}

impl From<ParameterPlaceMatch> for Option<ParameterPlace> {
    fn from(value: ParameterPlaceMatch) -> Self {
        match value {
            ParameterPlaceMatch::Placed(place) => Some(place),
            ParameterPlaceMatch::NotParameter => None,
        }
    }
}

/// Outcome of decoding what an import alias binds and targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportedNameMatch<'b> {
    /// The node is an import alias with this binding and target.
    Imported(ImportedName<'b>),
    /// The node is not an import alias.
    NotImportAlias,
}

impl<'b> From<Option<ImportedName<'b>>> for ImportedNameMatch<'b> {
    fn from(value: Option<ImportedName<'b>>) -> Self {
        match value {
            Some(imported) => Self::Imported(imported),
            None => Self::NotImportAlias,
        }
    }
}

impl<'b> From<ImportedNameMatch<'b>> for Option<ImportedName<'b>> {
    fn from(value: ImportedNameMatch<'b>) -> Self {
        match value {
            ImportedNameMatch::Imported(imported) => Some(imported),
            ImportedNameMatch::NotImportAlias => None,
        }
    }
}

/// Outcome of decoding a decorator's target and call arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecorationMatch<'b> {
    /// The node is a decorator with this target and argument text.
    Decorated(Decoration<'b>),
    /// The node is not a decorator.
    NotDecorator,
}

impl<'b> From<Option<Decoration<'b>>> for DecorationMatch<'b> {
    fn from(value: Option<Decoration<'b>>) -> Self {
        match value {
            Some(decoration) => Self::Decorated(decoration),
            None => Self::NotDecorator,
        }
    }
}

impl<'b> From<DecorationMatch<'b>> for Option<Decoration<'b>> {
    fn from(value: DecorationMatch<'b>) -> Self {
        match value {
            DecorationMatch::Decorated(decoration) => Some(decoration),
            DecorationMatch::NotDecorator => None,
        }
    }
}
