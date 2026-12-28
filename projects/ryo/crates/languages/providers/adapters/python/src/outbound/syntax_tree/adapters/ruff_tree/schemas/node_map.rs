//! Exhaustive O(1) mapping from `ruff_python_ast::NodeKind` / `AnyNodeRef` to Ryo Python kinds.

use super::super::types::StringContext;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::{AnyNodeRef, NodeKind as RuffNode, Stmt};
use ryo_language::{Flag, KindBits};

/// Fast classification of a Python `Stmt` into its `KindBits` and leaf-ness (without `operator_tag`).
#[derive(Clone, Copy)]
pub(in super::super) enum StmtKindInfo {
    /// Statement has `OperatorTag::Absent` with precomputed `KindBits` and leaf flag.
    NoTag(KindBits, Flag),
    /// Statement carries an operator tag (`Stmt::AugAssign`) and needs general dispatch.
    WithTag,
}

/// Build a non-leaf `StmtKindInfo` for a statement `Node`.
#[inline]
const fn stmt_branch(node: Node) -> StmtKindInfo {
    StmtKindInfo::NoTag(syntax_types::kind_bits(Kind::Node(node)), Flag::Lowered)
}

/// Build a leaf `StmtKindInfo` for a statement `Node`.
#[inline]
const fn stmt_leaf(node: Node) -> StmtKindInfo {
    StmtKindInfo::NoTag(syntax_types::kind_bits(Kind::Node(node)), Flag::Raised)
}

/// Classify a Python `Stmt` directly without going through `AnyNodeRef::kind()`.
#[inline]
pub(in super::super) const fn stmt_kind_info(stmt: &Stmt) -> StmtKindInfo {
    match stmt {
        Stmt::AugAssign(_) => StmtKindInfo::WithTag,
        Stmt::Assign(_) => const { stmt_branch(Node::Assign) },
        Stmt::Expr(_) => const { stmt_branch(Node::Expr) },
        Stmt::If(_) => const { stmt_branch(Node::If) },
        Stmt::Return(_) => const { stmt_branch(Node::Return) },
        Stmt::FunctionDef(node) if node.is_async => const { stmt_branch(Node::AsyncFunctionDef) },
        Stmt::FunctionDef(_) => const { stmt_branch(Node::FunctionDef) },
        Stmt::For(node) if node.is_async => const { stmt_branch(Node::AsyncFor) },
        Stmt::For(_) => const { stmt_branch(Node::For) },
        Stmt::AnnAssign(_) => const { stmt_branch(Node::AnnAssign) },
        Stmt::With(node) if node.is_async => const { stmt_branch(Node::AsyncWith) },
        Stmt::With(_) => const { stmt_branch(Node::With) },
        Stmt::ImportFrom(_) => const { stmt_branch(Node::ImportFrom) },
        Stmt::Import(_) => const { stmt_branch(Node::Import) },
        Stmt::ClassDef(_) => const { stmt_branch(Node::ClassDef) },
        Stmt::Assert(_) => const { stmt_branch(Node::Assert) },
        Stmt::Raise(_) => const { stmt_branch(Node::Raise) },
        Stmt::Try(_) => const { stmt_branch(Node::Try) },
        Stmt::While(_) => const { stmt_branch(Node::While) },
        Stmt::Delete(_) => const { stmt_branch(Node::Delete) },
        Stmt::TypeAlias(_) => const { stmt_branch(Node::TypeAlias) },
        Stmt::Match(_) => const { stmt_branch(Node::Match) },
        Stmt::Global(_) => const { stmt_branch(Node::Global) },
        Stmt::Nonlocal(_) => const { stmt_branch(Node::Nonlocal) },
        Stmt::Pass(_) => const { stmt_leaf(Node::Pass) },
        Stmt::Break(_) => const { stmt_leaf(Node::Break) },
        Stmt::Continue(_) => const { stmt_leaf(Node::Continue) },
        Stmt::IpyEscapeCommand(_) => {
            const {
                StmtKindInfo::NoTag(
                    syntax_types::kind_bits(Kind::Extra(Extra::IpyEscapeCommand)),
                    Flag::Raised,
                )
            }
        }
    }
}

/// Expands exhaustive single-table O(1) `base_any_node_kind_bits` and `map_ruff_node` functions.
macro_rules! node_kind_map {
    (
        nodes { $( $nd_src:ident => $nd_dst:ident, )* }
        node_groups { $( [ $( $ng_src:ident ),+ $(,)? ] => $ng_dst:ident, )* }
        extras { $( $ex_src:ident => $ex_dst:ident, )* }
        extra_groups { $( [ $( $eg_src:ident ),+ $(,)? ] => $eg_dst:ident, )* }
    ) => {
        /// Pure constant-table mapping from `AnyNodeRef` discriminant directly to `KindBits` (no `node.kind()` indirection).
        #[inline]
        const fn base_any_node_kind_bits(node: AnyNodeRef<'_>) -> KindBits {
            match node {
                $( AnyNodeRef::$nd_src(_) => const {
                    syntax_types::kind_bits(Kind::Node(Node::$nd_dst))
                }, )*
                $( $( AnyNodeRef::$ng_src(_) )|+ => const {
                    syntax_types::kind_bits(Kind::Node(Node::$ng_dst))
                }, )*
                $( AnyNodeRef::$ex_src(_) => const {
                    syntax_types::kind_bits(Kind::Extra(Extra::$ex_dst))
                }, )*
                $( $( AnyNodeRef::$eg_src(_) )|+ => const {
                    syntax_types::kind_bits(Kind::Extra(Extra::$eg_dst))
                }, )*
                AnyNodeRef::InterpolatedElement(_) => const {
                    syntax_types::kind_bits(Kind::Node(Node::FormattedValue))
                },
            }
        }

        /// Exhaustively map `ruff_python_ast::NodeKind` into Ryo's Python `Kind` vocabulary.
        #[inline]
        pub(in super::super) const fn map_ruff_node(kind: RuffNode, strings: StringContext) -> Kind {
            match kind {
                $( RuffNode::$nd_src => Kind::Node(Node::$nd_dst), )*
                $( $( RuffNode::$ng_src )|+ => Kind::Node(Node::$ng_dst), )*
                $( RuffNode::$ex_src => Kind::Extra(Extra::$ex_dst), )*
                $( $( RuffNode::$eg_src )|+ => Kind::Extra(Extra::$eg_dst), )*
                RuffNode::InterpolatedElement => match strings {
                    StringContext::Template => Kind::Node(Node::Interpolation),
                    StringContext::Formatted => Kind::Node(Node::FormattedValue),
                },
            }
        }
    };
}

node_kind_map! {
    nodes {
        ModModule => Module,
        ModExpression => Expression,
        StmtFunctionDef => FunctionDef,
        StmtClassDef => ClassDef,
        StmtReturn => Return,
        StmtDelete => Delete,
        StmtTypeAlias => TypeAlias,
        StmtAssign => Assign,
        StmtAugAssign => AugAssign,
        StmtAnnAssign => AnnAssign,
        StmtFor => For,
        StmtWhile => While,
        StmtIf => If,
        StmtWith => With,
        StmtMatch => Match,
        StmtRaise => Raise,
        StmtTry => Try,
        StmtAssert => Assert,
        StmtImport => Import,
        StmtImportFrom => ImportFrom,
        StmtGlobal => Global,
        StmtNonlocal => Nonlocal,
        StmtExpr => Expr,
        StmtPass => Pass,
        StmtBreak => Break,
        StmtContinue => Continue,
        ExceptHandlerExceptHandler => ExceptHandler,
        PatternMatchValue => MatchValue,
        PatternMatchSingleton => MatchSingleton,
        PatternMatchSequence => MatchSequence,
        PatternMatchMapping => MatchMapping,
        PatternMatchClass => MatchClass,
        PatternMatchStar => MatchStar,
        PatternMatchAs => MatchAs,
        PatternMatchOr => MatchOr,
        TypeParamTypeVar => TypeVar,
        TypeParamTypeVarTuple => TypeVarTuple,
        TypeParamParamSpec => ParamSpec,
        Comprehension => Comprehension,
        Parameters => Arguments,
        Parameter => Arg,
        Keyword => Keyword,
        Alias => Alias,
        WithItem => Withitem,
        MatchCase => MatchCase,
        ExprBoolOp => BoolOp,
        ExprNamed => NamedExpr,
        ExprBinOp => BinOp,
        ExprUnaryOp => UnaryOp,
        ExprLambda => Lambda,
        ExprIf => IfExp,
        ExprDict => Dict,
        ExprSet => Set,
        ExprListComp => ListComp,
        ExprSetComp => SetComp,
        ExprDictComp => DictComp,
        ExprGenerator => GeneratorExp,
        ExprAwait => Await,
        ExprYield => Yield,
        ExprYieldFrom => YieldFrom,
        ExprCompare => Compare,
        ExprCall => Call,
        ExprTString => TemplateStr,
        ExprAttribute => Attribute,
        ExprSubscript => Subscript,
        ExprStarred => Starred,
        ExprName => Name,
        ExprList => List,
        ExprTuple => Tuple,
        ExprSlice => Slice,
    }
    node_groups {
        [ExprFString, InterpolatedStringFormatSpec] => JoinedStr,
        [
            ExprStringLiteral,
            ExprBytesLiteral,
            ExprNumberLiteral,
            ExprBooleanLiteral,
            ExprNoneLiteral,
            ExprEllipsisLiteral,
            InterpolatedStringLiteralElement,
        ] => Constant,
    }
    extras {
        PatternArguments => PatternArguments,
        PatternKeyword => PatternKeyword,
        Arguments => CallArguments,
        ParameterWithDefault => ParameterWithDefault,
        Decorator => Decorator,
        ElifElseClause => ElifElseClause,
        TypeParams => TypeParams,
        FString => FStringPart,
        TString => TStringPart,
        StringLiteral => StringPart,
        BytesLiteral => BytesPart,
        Identifier => Identifier,
    }
    extra_groups {
        [StmtIpyEscapeCommand, ExprIpyEscapeCommand] => IpyEscapeCommand,
    }
}

/// Map a Ruff AST node directly to compile-time `KindBits`, preserving async and template-string forms.
#[inline]
pub(in super::super) fn node_kind_bits(node: AnyNodeRef<'_>, strings: StringContext) -> KindBits {
    if let AnyNodeRef::StmtFunctionDef(stmt) = node
        && stmt.is_async
    {
        return const { syntax_types::kind_bits(Kind::Node(Node::AsyncFunctionDef)) };
    }
    if let AnyNodeRef::StmtFor(stmt) = node
        && stmt.is_async
    {
        return const { syntax_types::kind_bits(Kind::Node(Node::AsyncFor)) };
    }
    if let AnyNodeRef::StmtWith(stmt) = node
        && stmt.is_async
    {
        return const { syntax_types::kind_bits(Kind::Node(Node::AsyncWith)) };
    }
    if matches!(node, AnyNodeRef::InterpolatedElement(_)) && strings == StringContext::Template {
        return const { syntax_types::kind_bits(Kind::Node(Node::Interpolation)) };
    }
    base_any_node_kind_bits(node)
}
