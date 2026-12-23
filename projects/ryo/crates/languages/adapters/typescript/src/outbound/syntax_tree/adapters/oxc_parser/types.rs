//! The types of the `oxc_parser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::nodes::types::Node;
use crate::outbound::syntax_tree::interface::Text;
use oxc_allocator::Allocator;
use oxc_ast::{
    AstKind,
    ast::{Argument, Expression, TSTypeParameterInstantiation},
};
use oxc_regular_expression::Options;
use rustc_hash::FxHashMap;
use ryo_language::{Count, FieldCode, walk::concepts::syntax_tree::schema::NodeLookup};
/// Evaluation of a subtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScriptEffect {
    /// No effectful production.
    Pure,
    /// At least one effectful production.
    Observable,
}
/// A different semantic node with the same span can still satisfy a read.
pub(super) enum ReadMiss {
    /// This property does not apply to the node.
    Property,
    /// No stable declaration or initializer exists.
    Binding,
    /// The expression is not a static string.
    Dynamic,
    /// No valid regular expression carrier exists.
    Pattern,
    /// The block has no requested fact.
    Block,
}

/// A transparent parser wrapper emits no grammar event of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GrammarMapping {
    /// Only the children are observable.
    Transparent,
    /// Emit this grammar node.
    Emit(Node),
}
/// Inputs to one invocation of the pattern parser.
pub(super) struct RegexInput<'a> {
    /// Body spelling in the original file.
    pub(super) body: Text<'a>,
    /// Decoded flags.
    pub(super) flags: Text<'a>,
    /// Quoted flag argument for the constructor parser.
    pub(super) carrier: RegexCarrier<'a>,
    /// Parser coordinates in the original file.
    pub(super) options: Options,
    /// Whether the body was statically available.
    pub(super) body_kind: RegexBody,
}

/// Parser input and flag spelling for a regular expression.
#[derive(Clone, Copy)]
pub(super) enum RegexCarrier<'a> {
    /// Slash-delimited literal.
    Literal,
    /// A constructor without an explicit flag argument.
    Constructor,
    /// A constructor with a string argument for flags.
    WithFlags(Text<'a>),
}
/// Whether the body is available to the parser.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RegexBody {
    /// Static body or an omitted argument.
    Static,
    /// Only the flag argument can be analyzed.
    Dynamic,
}
/// Incoming edge and live syntax.
#[derive(Clone, Copy)]
pub(super) struct Entry<'a, N> {
    /// Original syntax.
    pub(super) native: AstKind<'a>,
    /// Visible grammar kind.
    pub(super) production: Node,
    /// Incoming production.
    pub(super) parent: NodeLookup<N>,
    /// Sibling index.
    pub(super) index: Count,
    /// Role in parent.
    pub(super) field: FieldCode,
}
/// Indexed direct children of one expanded production.
#[derive(Default)]
pub(super) struct ScriptChildren<N> {
    /// Source order.
    pub(super) all: Vec<N>,
    /// Role order.
    pub(super) roles: FxHashMap<FieldCode, Vec<N>>,
}
/// Native invocation with random access to each argument.
pub(super) struct Invocation<'a> {
    /// Called expression.
    pub(super) callee: &'a Expression<'a>,
    /// Type arguments between callee and arguments.
    pub(super) types: NodeLookup<&'a TSTypeParameterInstantiation<'a>>,
    /// Argument list.
    pub(super) arguments: &'a [Argument<'a>],
}
/// Indexed child of a single invocation.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct InvocationEdge {
    /// Parent handle.
    pub(super) parent: Count,
    /// Position within the invocation.
    pub(super) index: Count,
}
/// A grammar production and its incoming role.
pub(super) struct ScriptSlot<'a> {
    /// Borrowed production.
    pub(super) native: AstKind<'a>,
    /// Field occupied in its parent.
    pub(super) field: FieldCode,
}
/// Catalog values for declaration kinds, declaration sites and literal targets.
#[derive(Clone, Copy, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub(super) enum BindingWord {
    /// Initial declaration.
    Primary,
    /// Later declaration.
    Additional,
    /// Imported namespace.
    Namespace,
    /// Formal parameter.
    Parameter,
    /// Import assignment.
    ImportEquals,
    /// Other variable binding.
    Variable,
    /// Static string initializer.
    String,
    /// Static template initializer.
    Template,
}

/// Reusable native allocation owned by one worker.
#[derive(Default)]
pub(crate) struct ScriptStorage(pub(crate) Allocator);

/// A visible native production.
pub(super) struct ScriptChild<'a>(pub(super) AstKind<'a>, pub(super) Node);
/// Buffer for a structural expression key.
#[derive(Default)]
pub(super) struct ExpressionBuffer(pub(super) String);
