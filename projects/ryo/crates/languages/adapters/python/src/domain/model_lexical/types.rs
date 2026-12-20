//! The types of the model's `lexical` part: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_names::types::{KeyHasher, NameCode};
use ruff_python_ast::AnyNodeRef;
use ryo_language::Count;
use ryo_language::EmbeddedMapping;
use ryo_language::Position;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasherDefault;

/// The file as the model's passes read it: the parser's own node of each place, its parent and where its subtree ends. A place
/// is the node's id for a node of the file's own tree; the walk hands the three columns over before its table is finished.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TypedTree<'t, 'a> {
    /// The embedded segments among the places, in the order of their first place: a place before the first of them is a node
    /// of the file's own tree, and its id.
    pub(crate) segments: &'t [EmbeddedSite],
    /// The parent of each node, by its place; the root is its own.
    pub(crate) parents: &'t [Position],
    /// Where the subtree of each node ends, by its place: the place after its last descendant.
    pub(crate) ends: &'t [Position],
    /// The parser's node of each place.
    pub(crate) nodes: &'t [AnyNodeRef<'a>],
    /// Whether the module postpones the evaluation of its annotations (`from __future__ import annotations`).
    pub(crate) annotations: BindingAnnotationTiming,
    /// Whether a bare annotated target declares a name in this source.
    pub(crate) declarations: AnnotatedDeclarations,
}

/// An embedded segment the walk wrote: the expression of a string the language reads as a type expression. The nodes of a
/// segment have consecutive places after the file's own nodes, and consecutive ids in the table from its root's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EmbeddedSite {
    /// The place of the string literal that holds the expression.
    pub(crate) host: Position,
    /// The place of the segment's root: its first node.
    pub(crate) first: Position,
    /// The id the table gave the segment's root.
    pub(crate) root: Position,
    /// How the segment's bytes map to the file's.
    pub(crate) mapping: EmbeddedMapping,
}

/// What a node is to the language's name rules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NodeClass {
    /// The module, or a lone expression read as one.
    Module,
    /// A `def`.
    FunctionDef,
    /// A `class`.
    ClassDef,
    /// A `lambda`.
    Lambda,
    /// A list comprehension.
    ListComp,
    /// A set comprehension.
    SetComp,
    /// A dictionary comprehension.
    DictComp,
    /// A generator expression.
    Generator,
    /// One `for ... in ... if ...` clause of a comprehension.
    Comprehension,
    /// A name expression.
    Name,
    /// An attribute expression.
    Attribute,
    /// An identifier that is not an expression: a definition's name, an attribute's, a keyword's.
    Identifier,
    /// One imported name.
    Alias,
    /// A parameter.
    Parameter,
    /// The parameters of a callable.
    Parameters,
    /// A parameter with its default.
    ParameterWithDefault,
    /// An `except` clause.
    ExceptHandler,
    /// An `as` pattern or a capture.
    MatchAs,
    /// A starred pattern.
    MatchStar,
    /// A mapping pattern.
    MatchMapping,
    /// A type variable.
    TypeVar,
    /// A type variable tuple.
    TypeVarTuple,
    /// A parameter specification.
    ParamSpec,
    /// The type parameters of a definition.
    TypeParams,
    /// A `global` statement.
    Global,
    /// A `nonlocal` statement.
    Nonlocal,
    /// A named expression (`:=`).
    NamedExpr,
    /// A `type` statement.
    TypeAlias,
    /// An annotated assignment.
    AnnAssign,
    /// An assignment.
    Assign,
    /// A `from ... import`.
    ImportFrom,
    /// An `import`.
    Import,
    /// Every other statement.
    Statement,
    /// Every other expression.
    Expression,
    /// Everything else.
    #[default]
    Other,
}

/// How a node opens a namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScopeForm {
    /// The module.
    Module,
    /// A function: its body runs when it is called.
    Function,
    /// A class: its body runs where it stands, and nested functions do not see its names.
    Class,
    /// A lambda: its body runs when it is called.
    Lambda,
    /// A list, set or dictionary comprehension: its body runs where it stands.
    Comprehension,
    /// A generator expression: its body runs when it is iterated.
    Generator,
}

/// Whether a node is a statement, an expression or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxForm {
    /// A statement.
    Statement,
    /// An expression.
    Expression,
    /// Neither.
    Neither,
}

/// What a name or attribute expression does with its target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NameUse {
    /// It reads it.
    #[default]
    Load,
    /// It binds it.
    Store,
    /// It deletes it.
    Delete,
}

/// Whether an expression is an annotation: of a parameter, of an annotated assignment, or a function's return annotation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AnnotationMark {
    /// It is not.
    #[default]
    Plain,
    /// It is, and Python evaluates it (or, when the file defers annotations, stores it to be evaluated later).
    Annotation,
    /// It is the annotation of a variable of a function, which Python never evaluates (PEP 526: "annotations for local
    /// variables will not be evaluated").
    Unevaluated,
}

/// Where a scope says a name it assigns is bound instead of in itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScopeRedirect {
    /// `global`: in the module.
    Global,
    /// `nonlocal`: in the nearest enclosing function that has the name (`LexicalModel::targets`).
    Nonlocal,
}

/// A name in a namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NamespaceKey {
    /// The scope whose namespace it is.
    pub scope: Position,
    /// The name.
    pub name: NameCode,
}

/// Something that leaves the origin of a name unproven after it: a wildcard import, or a deletion of the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NameHazard {
    /// The namespace it changes.
    pub scope: Position,
    /// The import's alias, or the deleted name.
    pub at: Position,
    /// The deleted name; the code of no name for a wildcard import.
    pub name: NameCode,
}

/// How many dots a `from` import starts with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ImportLevel(pub u32);

/// Whether an import gives its name another one with `as`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportRename {
    /// It keeps the imported name.
    Kept,
    /// It renames it.
    Renamed,
}

/// Where one imported name comes from, as its statement writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImportOrigin {
    /// The alias.
    pub at: Position,
    /// The dots of a `from` import; none for an `import`.
    pub level: Option<ImportLevel>,
    /// The module of a `from` import, when it names one; the code of no name otherwise.
    pub module: NameCode,
    /// The imported name, dotted as written.
    pub name: NameCode,
    /// The first name of the imported name: what an `import a.b` binds.
    pub head: NameCode,
    /// Whether the alias renames it.
    pub rename: ImportRename,
}

/// The lexical part of the model: one entry per node unless said otherwise, cleared between files.
#[derive(Clone, Debug, Default)]
pub(crate) struct LexicalModel {
    /// How many nodes the file has.
    pub nodes: Count,
    /// What each node is.
    pub class: Vec<NodeClass>,
    /// The scope each node is evaluated in.
    pub scope_of: Vec<Position>,
    /// The name a name expression or an identifier carries, and the attribute an attribute expression reads; the code of no
    /// name for every other node.
    pub name: Vec<NameCode>,
    /// What a name or attribute expression does with its target.
    pub usage: Vec<NameUse>,
    /// Whether the node is an annotation.
    pub annotation: Vec<AnnotationMark>,
    /// The `global` and `nonlocal` names of each scope: the first declaration of a name in a scope is the one that holds.
    pub declared: BTreeMap<NamespaceKey, ScopeRedirect>,
    /// The function each `nonlocal` name of a scope is bound in, when it is not the nearest function around the scope: the
    /// nearest enclosing function that binds the name (Language Reference 7.13), a function that declares the name
    /// `nonlocal` itself passed through.
    pub targets: HashMap<NamespaceKey, Position, BuildHasherDefault<KeyHasher>>,
    /// The nodes that may define a name, in source order.
    pub binders: Vec<Position>,
    /// The deleted name expressions, in source order.
    pub deleted: Vec<Position>,
    /// The wildcard imports and deletions, in source order.
    pub hazards: Vec<NameHazard>,
    /// Where each imported name comes from, in source order.
    pub imports: Vec<ImportOrigin>,
}

/// Whether a node class opens a lexical scope namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScopeOpening {
    /// Opens a scope with this form.
    Opens(ScopeForm),
    /// Does not open a scope.
    NotScope,
}

impl From<Option<ScopeForm>> for ScopeOpening {
    fn from(value: Option<ScopeForm>) -> Self {
        match value {
            Some(form) => Self::Opens(form),
            None => Self::NotScope,
        }
    }
}

impl From<ScopeOpening> for Option<ScopeForm> {
    fn from(value: ScopeOpening) -> Self {
        match value {
            ScopeOpening::Opens(form) => Some(form),
            ScopeOpening::NotScope => None,
        }
    }
}

/// Import origin carried when opening a lexical node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AliasOrigin {
    /// The node is an import alias with this origin.
    Imported(ImportOrigin),
    /// The node is not an import alias.
    NotAlias,
}

impl From<Option<ImportOrigin>> for AliasOrigin {
    fn from(value: Option<ImportOrigin>) -> Self {
        match value {
            Some(origin) => Self::Imported(origin),
            None => Self::NotAlias,
        }
    }
}

impl From<AliasOrigin> for Option<ImportOrigin> {
    fn from(value: AliasOrigin) -> Self {
        match value {
            AliasOrigin::Imported(origin) => Some(origin),
            AliasOrigin::NotAlias => None,
        }
    }
}

/// Outcome of querying a scope's `global`/`nonlocal` declaration for a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RedirectTarget {
    /// The scope declares this redirect for the name.
    Redirected(ScopeRedirect),
    /// The scope does not redirect the name.
    Unredirected,
}

impl From<Option<ScopeRedirect>> for RedirectTarget {
    fn from(value: Option<ScopeRedirect>) -> Self {
        match value {
            Some(redirect) => Self::Redirected(redirect),
            None => Self::Unredirected,
        }
    }
}

impl From<RedirectTarget> for Option<ScopeRedirect> {
    fn from(value: RedirectTarget) -> Self {
        match value {
            RedirectTarget::Redirected(redirect) => Some(redirect),
            RedirectTarget::Unredirected => None,
        }
    }
}

/// Outcome of resolving a typed AST node reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FoundNode<'f> {
    /// A typed syntax node was resolved.
    Present(AnyNodeRef<'f>),
    /// No typed syntax node exists for the query.
    Absent,
}

impl<'f> From<Option<AnyNodeRef<'f>>> for FoundNode<'f> {
    fn from(value: Option<AnyNodeRef<'f>>) -> Self {
        match value {
            Some(node) => Self::Present(node),
            None => Self::Absent,
        }
    }
}

impl<'f> From<FoundNode<'f>> for Option<AnyNodeRef<'f>> {
    fn from(value: FoundNode<'f>) -> Self {
        match value {
            FoundNode::Present(node) => Some(node),
            FoundNode::Absent => None,
        }
    }
}
