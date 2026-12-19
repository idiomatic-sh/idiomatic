//! The types of the `name_facts` concept: what an import binds and names, and what a decorator names and is handed.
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
