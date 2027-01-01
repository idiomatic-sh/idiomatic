//! Hierarchical continuation frames and state enums for the strictly iterative Go 1.24 parser.

use crate::parser_stmt_frames::{
    GoExprFrame, GoForFrame, GoPostfixFrame, GoStmtFrame, GoSwitchFrame,
};
use crate::schema::{ExprNest, GoDraftNodeId};
use crate::syntax::NodeKind;
use ryo_parser::tree::schema::SourceOffset;

/// Kind of grouped declaration block currently being parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoGroupDeclKind {
    /// Grouped `import ( ... )` inside `ImportSpecList`.
    Import,
    /// Grouped `const ( ... )` directly inside `ConstDeclaration`.
    Const,
    /// Grouped `var ( ... )` inside `VarSpecList`.
    Var,
    /// Grouped `type ( ... )` directly inside `TypeDeclaration`.
    Type,
}

/// Whether a `parameter_list` uses named parameters or unnamed type-only items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoParamStyle {
    /// Named parameters (e.g. `a, b int`, `x ...string`).
    Named,
    /// Unnamed type-only parameters (e.g. `int, string`, `...any`).
    Unnamed,
}

/// Classification of a `[...]` bracket group following an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoBracketForm {
    /// Slice expression (`a[lo:hi]` or `a[lo:hi:max]`).
    Slice,
    /// Generic call type arguments (`f[T, U](x)`).
    TypeArgsForCall,
    /// Generic composite literal type (`T[int]{}`).
    TypeArgsForComposite,
    /// Standalone generic type instantiation (`T[int, string]` or `T[[]int]`).
    TypeInstantiation,
    /// Ordinary index expression (`a[i]`).
    Index,
}

/// Body requirement for callable productions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoCallableBodyRule {
    /// Body `{ ... }` is forbidden (`FunctionType`, `MethodElem`).
    Forbidden,
    /// Body `{ ... }` is optional (`FunctionDeclaration`, `MethodDeclaration`).
    Optional,
    /// Body `{ ... }` is mandatory (`FuncLiteral`).
    Required,
}

/// Top-level iterative parser continuation frame dispatched to one focused sub-module.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoParseFrame {
    /// Top-level and declaration frames (`parser_decl`).
    Decl(GoDeclFrame),
    /// Core type frames (`parser_types`).
    Type(GoTypeFrame),
    /// Parameter, type-parameter, type-argument, and type-elem frames (`parser_params`).
    Param(GoParamFrame),
    /// Block, statement-list, simple-statement, and `if` frames (`parser_stmt`).
    Stmt(GoStmtFrame),
    /// `for`, `for_clause`, and `range_clause` frames (`parser_for`).
    For(GoForFrame),
    /// `switch`, type-`switch`, and `select` frames (`parser_switch`).
    Switch(GoSwitchFrame),
    /// Pratt expression prefix/infix/postfix dispatch frames (`parser_expr`).
    Expr(GoExprFrame),
    /// Call, conversion, index, slice, instantiation, and composite-literal frames (`parser_postfix`).
    Postfix(GoPostfixFrame),
}

/// Explicit Go `SourceFile` grammar phase (`PackageClause ";" { ImportDecl ";" } { TopLevelDecl ";" }`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoTopLevelPhase {
    /// Expecting the single mandatory leading `package <ident>` clause.
    ExpectPackage,
    /// Expecting zero or more `import` declarations or the first non-import top-level declaration.
    ImportsOrDecls,
    /// Expecting zero or more top-level `const`/`var`/`type`/`func` declarations (`import` forbidden).
    DeclsOnly,
}

/// Top-level and declaration parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoDeclFrame {
    /// Parse next top-level item inside `SourceFile`.
    TopLevelNext {
        /// `SourceFile` draft node index.
        root: GoDraftNodeId,
        /// Last appended direct child of `root`.
        last_child: GoDraftNodeId,
        /// Active `SourceFile` production phase.
        phase: GoTopLevelPhase,
    },
    /// Attach completed top-level declaration onto `SourceFile` and consume terminator.
    TopLevelAfter {
        /// `SourceFile` draft node index.
        root: GoDraftNodeId,
        /// Previous last child of `root`.
        last_child: GoDraftNodeId,
        /// Next `SourceFile` production phase after this item finishes.
        next_phase: GoTopLevelPhase,
    },
    /// Parse next spec inside grouped `import`/`const`/`var`/`type` `(...)`.
    GroupSpecNext {
        /// Enclosing declaration or spec-list node.
        container: GoDraftNodeId,
        /// Last appended spec child.
        last_child: GoDraftNodeId,
        /// Outer declaration node whose `end` updates at `)`.
        outer_decl: GoDraftNodeId,
        /// Which declaration group kind is active.
        kind: GoGroupDeclKind,
    },
    /// Attach one completed grouped spec and consume separator.
    GroupSpecAfter {
        /// Enclosing declaration or spec-list node.
        container: GoDraftNodeId,
        /// Previous last child of `container`.
        last_child: GoDraftNodeId,
        /// Outer declaration node whose `end` updates at `)`.
        outer_decl: GoDraftNodeId,
        /// Which declaration group kind is active.
        kind: GoGroupDeclKind,
    },
    /// Parse `= expr_list` after optional `ConstSpec` type.
    ConstSpecAfterType {
        /// `ConstSpec` draft node index.
        spec: GoDraftNodeId,
        /// Last child of `spec`.
        last_child: GoDraftNodeId,
    },
    /// Attach `ExpressionList` value child to `ConstSpec` or `VarSpec`.
    ValueSpecAfterExprList {
        /// `ConstSpec` or `VarSpec` draft node index.
        spec: GoDraftNodeId,
        /// Last child of `spec`.
        last_child: GoDraftNodeId,
    },
    /// Parse optional `= expr_list` after `VarSpec` type.
    VarSpecAfterType {
        /// `VarSpec` draft node index.
        spec: GoDraftNodeId,
        /// Last child of `spec`.
        last_child: GoDraftNodeId,
    },
    /// Continue `TypeSpec` or `TypeAlias` after optional `TypeParameterList`.
    TypeSpecAfterTParams {
        /// `TypeSpec` draft node index.
        spec: GoDraftNodeId,
        /// Last child of `spec`.
        last_child: GoDraftNodeId,
    },
    /// Attach type body to `TypeSpec` / `TypeAlias` and push `spec`.
    TypeSpecFinish {
        /// `TypeSpec` or `TypeAlias` draft node index.
        spec: GoDraftNodeId,
        /// Last child of `spec`.
        last_child: GoDraftNodeId,
    },
    /// Continue `FunctionDeclaration` after optional `TypeParameterList`.
    FuncAfterTParams {
        /// `FunctionDeclaration` draft node index.
        func: GoDraftNodeId,
        /// Last child of `func`.
        last_child: GoDraftNodeId,
    },
    /// Continue `MethodDeclaration` after `receiver: ParameterList`.
    MethodAfterReceiver {
        /// `MethodDeclaration` draft node index.
        func: GoDraftNodeId,
    },
    /// Continue callable after `parameters`.
    CallableAfterParams {
        /// Enclosing callable node.
        callable: GoDraftNodeId,
        /// Last child of `callable`.
        last_child: GoDraftNodeId,
        /// Body requirement for this callable.
        body_rule: GoCallableBodyRule,
    },
    /// Continue callable after optional `result`.
    CallableAfterResult {
        /// Enclosing callable node.
        callable: GoDraftNodeId,
        /// Last child of `callable`.
        last_child: GoDraftNodeId,
        /// Body requirement for this callable.
        body_rule: GoCallableBodyRule,
    },
    /// Attach `body: Block` onto callable and push `callable`.
    CallableFinishBody {
        /// Enclosing callable node.
        callable: GoDraftNodeId,
        /// Last child of `callable`.
        last_child: GoDraftNodeId,
    },
}

/// Core Go type parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoTypeFrame {
    /// Parse a full Go `_type`.
    ParseType,
    /// Parse a Go `_simple_type`.
    ParseSimpleType,
    /// Wrap parsed type in `PointerType` (`*T`).
    FinishPointer {
        /// Start byte offset of `*`.
        start: SourceOffset,
    },
    /// Wrap parsed type in `NegatedType` (`~T`).
    FinishNegated {
        /// Start byte offset of `~`.
        start: SourceOffset,
    },
    /// Wrap parsed type in `ParenthesizedType` (`(T)`).
    FinishParen {
        /// Start byte offset of `(`.
        start: SourceOffset,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
    /// Finish `[len]` in `ArrayType` then parse element type.
    ArrayAfterLen {
        /// `ArrayType` draft node index.
        arr: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Finish `SliceType`, `ArrayType`, or `ImplicitLengthArrayType` after element type.
    FinishElem {
        /// Enclosing slice or array draft node index.
        node: GoDraftNodeId,
        /// Previous last child of `node`.
        last_child: GoDraftNodeId,
    },
    /// Finish `MapType` key type then parse value type.
    MapAfterKey {
        /// `MapType` draft node index.
        map: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Finish `MapType` or `ChannelType` after value type.
    FinishValue {
        /// Enclosing `MapType` or `ChannelType` draft node index.
        node: GoDraftNodeId,
        /// Previous last child of `node`.
        last_child: GoDraftNodeId,
    },
    /// Attach `type_arguments` onto `GenericType`.
    FinishGeneric {
        /// `GenericType` draft node index.
        generic: GoDraftNodeId,
        /// Base type node index.
        base: GoDraftNodeId,
    },
    /// Parse next field inside `FieldDeclarationList`.
    StructFieldNext {
        /// `FieldDeclarationList` draft node index.
        list: GoDraftNodeId,
        /// Last appended `FieldDeclaration` child.
        last_child: GoDraftNodeId,
        /// Enclosing `StructType` draft node index.
        struct_node: GoDraftNodeId,
    },
    /// Attach parsed type onto `FieldDeclaration`, optional tag, and terminator.
    StructFieldFinish {
        /// `FieldDeclaration` draft node index.
        decl: GoDraftNodeId,
        /// Last child of `decl`.
        last_child: GoDraftNodeId,
        /// Enclosing `FieldDeclarationList` draft node index.
        list: GoDraftNodeId,
        /// Previous last child of `list`.
        list_last: GoDraftNodeId,
        /// Enclosing `StructType` draft node index.
        struct_node: GoDraftNodeId,
    },
    /// Parse next element (`MethodElem` or `TypeElem`) inside `InterfaceType`.
    InterfaceElemNext {
        /// `InterfaceType` draft node index.
        iface: GoDraftNodeId,
        /// Last appended element child.
        last_child: GoDraftNodeId,
    },
    /// Attach completed element onto `InterfaceType` and consume terminator.
    InterfaceElemAfter {
        /// `InterfaceType` draft node index.
        iface: GoDraftNodeId,
        /// Previous last child of `iface`.
        last_child: GoDraftNodeId,
    },
}

/// Parameter, type-parameter, type-argument, and type-elem parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoParamFrame {
    /// Parse `ParameterList` (`(...)`).
    ParseParamList,
    /// Parse next parameter group inside `ParameterList`.
    ParamNext {
        /// `ParameterList` draft node index.
        list: GoDraftNodeId,
        /// Last appended parameter declaration child.
        last_child: GoDraftNodeId,
        /// Parameter naming style.
        style: GoParamStyle,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
    /// Attach parsed type onto `ParameterDeclaration` / `VariadicParameterDeclaration`.
    ParamAfterType {
        /// Parameter declaration draft node index.
        decl: GoDraftNodeId,
        /// Last child of `decl`.
        last_child: GoDraftNodeId,
        /// Enclosing `ParameterList` draft node index.
        list: GoDraftNodeId,
        /// Previous last child of `list`.
        list_last: GoDraftNodeId,
        /// Parameter naming style.
        style: GoParamStyle,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
    /// Parse `TypeParameterList` (`[T any, U ~int]`).
    ParseTypeParamList,
    /// Parse next `TypeParameterDeclaration` inside `TypeParameterList`.
    TypeParamNext {
        /// `TypeParameterList` draft node index.
        list: GoDraftNodeId,
        /// Last appended declaration child.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Attach parsed `TypeConstraint` onto `TypeParameterDeclaration`.
    TypeParamAfterConstraint {
        /// `TypeParameterDeclaration` draft node index.
        decl: GoDraftNodeId,
        /// Last appended `name` child.
        last_child: GoDraftNodeId,
        /// Enclosing `TypeParameterList`.
        list: GoDraftNodeId,
        /// Previous last child of `list`.
        list_last: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Parse `TypeArguments` (`[T, U]`).
    ParseTypeArgs,
    /// Parse next `TypeElem` inside `TypeArguments`.
    TypeArgNext {
        /// `TypeArguments` draft node index.
        list: GoDraftNodeId,
        /// Last appended `TypeElem`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Attach completed `TypeElem` onto `TypeArguments`.
    TypeArgAfter {
        /// `TypeArguments` draft node index.
        list: GoDraftNodeId,
        /// Previous last child of `list`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Parse one `TypeElem` or `TypeConstraint` (`T1 | T2 | ...`).
    ParseTypeElem {
        /// Target node kind (`NodeKind::TypeElem` or `NodeKind::TypeConstraint`).
        kind: NodeKind,
    },
    /// Attach one `_type` term to `TypeElem`/`TypeConstraint` and continue on `|`.
    TypeElemAfterTerm {
        /// `TypeElem` or `TypeConstraint` draft node index.
        elem: GoDraftNodeId,
        /// Previous last child of `elem`.
        last_child: GoDraftNodeId,
    },
}
