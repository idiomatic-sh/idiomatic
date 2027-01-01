//! Statement, control-flow, expression, and postfix continuation frames for the Go 1.24 parser.

use crate::schema::{ExprNest, GoDraftNodeId, GoPrec};
use crate::syntax::Field;
use crate::tokens::Operator;
use ryo_parser::tree::schema::SourceOffset;

/// Stop delimiter for iterative `StatementList` parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoStmtListStop {
    /// Stop at `}` (block body).
    Rbrace,
    /// Stop at `case`, `default`, or `}` (switch/select case body).
    CaseOrRbrace,
}

/// Context controlling whether `.(type)` stops postfix parsing in a type-switch guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoSwitchGuardCtx {
    /// Normal expression context where `.(type)` is invalid.
    Normal,
    /// Top-level expression of a type-switch guard before `.(type)`.
    TypeSwitchGuard,
}

/// Which switch/select body loop is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoSwitchBodyFlavor {
    /// `ExpressionSwitchStatement` (`ExpressionCase` | `DefaultCase`).
    ExprSwitch,
    /// `TypeSwitchStatement` (`TypeCase` | `DefaultCase`).
    TypeSwitch,
    /// `SelectStatement` (`CommunicationCase` | `DefaultCase`).
    Select,
}

/// Block, statement-list, simple-statement, and `if`-statement parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoStmtFrame {
    /// Parse a `{ ... }` `Block`.
    ParseBlock,
    /// Close `Block` after its `StatementList` finishes.
    FinishBlock {
        /// `Block` draft node index.
        block: GoDraftNodeId,
        /// `StatementList` draft node index.
        stmt_list: GoDraftNodeId,
    },
    /// Parse next statement inside a `StatementList`.
    StmtListNext {
        /// `StatementList` draft node index.
        list: GoDraftNodeId,
        /// Last appended statement child.
        last_child: GoDraftNodeId,
        /// Delimiter terminating this statement list.
        stop: GoStmtListStop,
    },
    /// Attach completed statement to `StatementList` and enforce separator.
    StmtListAfter {
        /// `StatementList` draft node index.
        list: GoDraftNodeId,
        /// Previous last child of `list`.
        last_child: GoDraftNodeId,
        /// Delimiter terminating this statement list.
        stop: GoStmtListStop,
    },
    /// Parse one Go `_statement`.
    ParseStmt,
    /// Attach statement body onto `LabeledStatement`.
    FinishLabeled {
        /// `LabeledStatement` draft node index.
        labeled: GoDraftNodeId,
        /// `LabelName` child node index.
        label_node: GoDraftNodeId,
    },
    /// Wrap single child into `ReturnStatement`, `GoStatement`, `DeferStatement`, or single-spec decl.
    FinishSingleChild {
        /// Enclosing statement or declaration node.
        stmt: GoDraftNodeId,
    },
    /// Parse a simple statement.
    ParseSimpleStmt,
    /// Decide simple statement flavor after first expression.
    SimpleAfterFirst {
        /// `ExpressionList` if comma-separated, else `GoDraftNodeId::NONE`.
        lhs_list: GoDraftNodeId,
        /// Last child of `lhs_list`.
        lhs_last: GoDraftNodeId,
    },
    /// Finish `SendStatement` after RHS expression.
    FinishSend {
        /// `SendStatement` draft node index.
        send: GoDraftNodeId,
        /// `channel` child node index.
        channel: GoDraftNodeId,
    },
    /// Finish `AssignmentStatement` or `ShortVarDeclaration` after RHS `ExpressionList`.
    FinishAssign {
        /// Enclosing assignment or short-var declaration draft node index.
        stmt: GoDraftNodeId,
        /// `left` `ExpressionList` child node index.
        lhs: GoDraftNodeId,
    },
    /// Handle `if` header after first simple statement.
    IfAfterFirst {
        /// `IfStatement` draft node index.
        if_node: GoDraftNodeId,
        /// Saved `xnest` before entering `if` header.
        saved_xnest: ExprNest,
    },
    /// Handle `if` after condition expression.
    IfAfterCond {
        /// `IfStatement` draft node index.
        if_node: GoDraftNodeId,
        /// Previous last child of `if_node`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored before parsing `{ ... }`.
        saved_xnest: ExprNest,
    },
    /// Handle `if` after consequence `Block`.
    IfAfterConsequence {
        /// `IfStatement` draft node index.
        if_node: GoDraftNodeId,
        /// Previous last child of `if_node`.
        last_child: GoDraftNodeId,
    },
    /// Attach `alternative` onto `IfStatement`.
    IfFinishAlternative {
        /// `IfStatement` draft node index.
        if_node: GoDraftNodeId,
        /// Previous last child of `if_node`.
        last_child: GoDraftNodeId,
    },
}

/// `for`, `for_clause`, and `range_clause` parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoForFrame {
    /// Handle `for` header after first expression.
    AfterFirstExpr {
        /// `ForStatement` draft node index.
        for_node: GoDraftNodeId,
        /// `ExpressionList` if comma-separated, else `GoDraftNodeId::NONE`.
        lhs_list: GoDraftNodeId,
        /// Last child of `lhs_list`.
        lhs_last: GoDraftNodeId,
        /// Saved `xnest` before entering `for` header.
        saved_xnest: ExprNest,
    },
    /// Handle `for` after completing initial simple statement.
    AfterSimple {
        /// `ForStatement` draft node index.
        for_node: GoDraftNodeId,
        /// Saved `xnest` before entering `for` header.
        saved_xnest: ExprNest,
    },
    /// Finish `RangeClause` after RHS expression.
    AfterRangeRhs {
        /// `ForStatement` draft node index.
        for_node: GoDraftNodeId,
        /// `RangeClause` draft node index.
        range_node: GoDraftNodeId,
        /// Previous last child of `range_node`.
        range_last: GoDraftNodeId,
        /// Saved `xnest` restored before body.
        saved_xnest: ExprNest,
    },
    /// Handle `ForClause` after optional condition expression.
    ClauseAfterCond {
        /// `ForStatement` draft node index.
        for_node: GoDraftNodeId,
        /// `ForClause` draft node index.
        clause: GoDraftNodeId,
        /// Previous last child of `clause`.
        clause_last: GoDraftNodeId,
        /// Saved `xnest` restored before body.
        saved_xnest: ExprNest,
    },
    /// Handle `ForClause` after optional update simple statement.
    ClauseAfterUpdate {
        /// `ForStatement` draft node index.
        for_node: GoDraftNodeId,
        /// `ForClause` draft node index.
        clause: GoDraftNodeId,
        /// Previous last child of `clause`.
        clause_last: GoDraftNodeId,
        /// Saved `xnest` restored before body.
        saved_xnest: ExprNest,
    },
    /// Attach `body: Block` onto `ForStatement`.
    FinishBody {
        /// `ForStatement` draft node index.
        for_node: GoDraftNodeId,
        /// Previous header child of `for_node`.
        last_child: GoDraftNodeId,
    },
}

/// `switch`, type-`switch`, and `select` parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoSwitchFrame {
    /// Handle `ExpressionSwitchStatement` after first simple statement.
    ExprAfterFirst {
        /// `ExpressionSwitchStatement` draft node index.
        switch_node: GoDraftNodeId,
        /// Saved `xnest` before entering `switch` header.
        saved_xnest: ExprNest,
    },
    /// Handle `ExpressionSwitchStatement` after optional switch value expression.
    ExprAfterVal {
        /// `ExpressionSwitchStatement` draft node index.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored before `{`.
        saved_xnest: ExprNest,
    },
    /// Handle `TypeSwitchStatement` after optional `initializer;`.
    TypeAfterInit {
        /// `TypeSwitchStatement` draft node index.
        switch_node: GoDraftNodeId,
        /// Saved `xnest` before entering `switch` header.
        saved_xnest: ExprNest,
    },
    /// Handle `TypeSwitchStatement` after `value` expression before `.(type)`.
    TypeAfterVal {
        /// `TypeSwitchStatement` draft node index.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored before `{`.
        saved_xnest: ExprNest,
        /// Saved `GoSwitchGuardCtx` restored after `.(type)`.
        saved_guard: GoSwitchGuardCtx,
    },
    /// Parse next `case` or `default` clause inside `switch` or `select`.
    CaseNext {
        /// Enclosing switch or select draft node index.
        switch_node: GoDraftNodeId,
        /// Last appended case child.
        last_child: GoDraftNodeId,
        /// Which switch/select construct is active.
        flavor: GoSwitchBodyFlavor,
    },
    /// Finish `ExpressionCase` header after value `ExpressionList`.
    ExprCaseAfterVal {
        /// `ExpressionCase` draft node index.
        case_node: GoDraftNodeId,
        /// Enclosing `ExpressionSwitchStatement`.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        switch_last: GoDraftNodeId,
    },
    /// Parse next comma-separated `_type` inside `TypeCase`.
    TypeCaseNextType {
        /// `TypeCase` draft node index.
        case_node: GoDraftNodeId,
        /// Last appended `type` child.
        last_child: GoDraftNodeId,
        /// Enclosing `TypeSwitchStatement`.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        switch_last: GoDraftNodeId,
    },
    /// Attach parsed `_type` to `TypeCase`.
    TypeCaseAfterType {
        /// `TypeCase` draft node index.
        case_node: GoDraftNodeId,
        /// Previous last child of `case_node`.
        last_child: GoDraftNodeId,
        /// Enclosing `TypeSwitchStatement`.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        switch_last: GoDraftNodeId,
    },
    /// Handle `CommunicationCase` after first expression.
    CommCaseAfterFirst {
        /// `CommunicationCase` draft node index.
        case_node: GoDraftNodeId,
        /// `ExpressionList` if comma-separated, else `GoDraftNodeId::NONE`.
        lhs_list: GoDraftNodeId,
        /// Last child of `lhs_list`.
        lhs_last: GoDraftNodeId,
        /// Enclosing `SelectStatement`.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        switch_last: GoDraftNodeId,
    },
    /// Finish `SendStatement` or `ReceiveStatement` RHS inside `CommunicationCase`.
    CommCaseAfterRhs {
        /// `CommunicationCase` draft node index.
        case_node: GoDraftNodeId,
        /// `SendStatement` or `ReceiveStatement` draft node index.
        comm: GoDraftNodeId,
        /// Previous last child of `comm`.
        comm_last: GoDraftNodeId,
        /// Field role for the RHS expression.
        rhs_role: Field,
        /// Enclosing `SelectStatement`.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        switch_last: GoDraftNodeId,
    },
    /// Finish a `case`/`default` clause after its optional `StatementList`.
    CaseFinishBody {
        /// Case draft node index.
        case_node: GoDraftNodeId,
        /// Previous last child of `case_node`.
        last_child: GoDraftNodeId,
        /// `StatementList` draft node index.
        stmt_list: GoDraftNodeId,
        /// Enclosing switch/select node.
        switch_node: GoDraftNodeId,
        /// Previous last child of `switch_node`.
        switch_last: GoDraftNodeId,
        /// Switch body flavor to continue.
        flavor: GoSwitchBodyFlavor,
    },
}

/// Core Pratt expression parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoExprFrame {
    /// Parse a comma-separated `ExpressionList`.
    ParseList,
    /// Attach one expression to `ExpressionList` and continue on `,`.
    ListAfterItem {
        /// `ExpressionList` draft node index.
        list: GoDraftNodeId,
        /// Previous last child of `list`.
        last_child: GoDraftNodeId,
    },
    /// Parse an expression with minimum binary precedence `min_prec`.
    Parse {
        /// Minimum binary operator precedence to consume.
        min_prec: GoPrec,
    },
    /// Parse a prefix/primary expression.
    ParsePrefix,
    /// Continue Pratt binary infix loop at `min_prec`.
    Infix {
        /// Minimum binary operator precedence to consume.
        min_prec: GoPrec,
    },
    /// Wrap parsed RHS with `lhs` into `BinaryExpression`.
    FinishBinary {
        /// Left operand draft node index.
        lhs: GoDraftNodeId,
        /// Binary operator token.
        op: Operator,
    },
    /// Wrap parsed operand into `UnaryExpression`.
    FinishUnary {
        /// Start byte offset of the unary operator.
        start: SourceOffset,
        /// Unary operator token.
        op: Operator,
    },
    /// Run iterative postfix loop (`.`, `[`, `(`, `{`) on top expression.
    Postfix,
    /// Finish `ParenthesizedExpression` after inner expression.
    FinishParen {
        /// Start byte offset of `(`.
        start: SourceOffset,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
    /// Finish `TypeAssertionExpression` after asserted `_type`.
    FinishTypeAssertion {
        /// Receiver operand draft node index.
        operand: GoDraftNodeId,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
}

/// Call, conversion, index, slice, instantiation, and composite-literal parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoPostfixFrame {
    /// Finish `CallExpression` with generic `TypeArguments`.
    CallAfterTypeArgs {
        /// Function operand draft node index.
        func: GoDraftNodeId,
    },
    /// Parse `ArgumentList` (`(...)`) and attach to `CallExpression`.
    CallArgNext {
        /// `CallExpression` draft node index.
        call: GoDraftNodeId,
        /// Previous last child of `call`.
        call_last: GoDraftNodeId,
        /// `ArgumentList` draft node index.
        args: GoDraftNodeId,
        /// Last appended argument child.
        args_last: GoDraftNodeId,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
    /// Attach one argument onto `ArgumentList`.
    CallArgAfter {
        /// `CallExpression` draft node index.
        call: GoDraftNodeId,
        /// Previous last child of `call`.
        call_last: GoDraftNodeId,
        /// `ArgumentList` draft node index.
        args: GoDraftNodeId,
        /// Previous last child of `args`.
        args_last: GoDraftNodeId,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
    /// Finish `TypeConversionExpression` (`T(x)` or `T(x,)`).
    FinishTypeConversion {
        /// Conversion target type draft node index.
        ty: GoDraftNodeId,
        /// Saved `xnest` restored after `)`.
        saved_xnest: ExprNest,
    },
    /// Finish `IndexExpression` (`a[i]`).
    FinishIndex {
        /// Indexed operand draft node index.
        operand: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Continue `SliceExpression` after optional `start`.
    SliceAfterStart {
        /// `SliceExpression` draft node index.
        slice: GoDraftNodeId,
        /// Last child of `slice`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Continue `SliceExpression` after optional `end`.
    SliceAfterEnd {
        /// `SliceExpression` draft node index.
        slice: GoDraftNodeId,
        /// Previous last child of `slice`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Finish 3-index `SliceExpression` after `capacity`.
    SliceAfterCap {
        /// `SliceExpression` draft node index.
        slice: GoDraftNodeId,
        /// Previous last child of `slice`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Parse next `_type` inside `TypeInstantiationExpression`.
    TypeInstNext {
        /// `TypeInstantiationExpression` draft node index.
        inst: GoDraftNodeId,
        /// Last appended child of `inst`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Attach one `_type` argument onto `TypeInstantiationExpression`.
    TypeInstAfter {
        /// `TypeInstantiationExpression` draft node index.
        inst: GoDraftNodeId,
        /// Previous last child of `inst`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `]`.
        saved_xnest: ExprNest,
    },
    /// Finish `GenericType` in expression position before `{...}`.
    GenericAfterArgs {
        /// Converted base type (`TypeIdentifier` or `QualifiedType`).
        base: GoDraftNodeId,
    },
    /// Attach `body: LiteralValue` onto `CompositeLiteral`.
    FinishCompositeLit {
        /// Composite literal type draft node index.
        ty: GoDraftNodeId,
    },
    /// Parse `{ ... }` `LiteralValue`.
    ParseLiteralValue,
    /// Parse next element inside `LiteralValue`.
    LitValNext {
        /// `LiteralValue` draft node index.
        lit: GoDraftNodeId,
        /// Last appended element child.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `}`.
        saved_xnest: ExprNest,
    },
    /// Wrap parsed item in `LiteralElement`, check for `:`, and continue `LiteralValue`.
    LitValAfterFirst {
        /// `LiteralValue` draft node index.
        lit: GoDraftNodeId,
        /// Previous last child of `lit`.
        last_child: GoDraftNodeId,
        /// Saved `xnest` restored after `}`.
        saved_xnest: ExprNest,
    },
    /// Finish `KeyedElement` after parsing value item.
    LitValAfterKeyedVal {
        /// `LiteralValue` draft node index.
        lit: GoDraftNodeId,
        /// Previous last child of `lit`.
        last_child: GoDraftNodeId,
        /// `KeyedElement` draft node index.
        keyed: GoDraftNodeId,
        /// `key: LiteralElement` draft node index.
        key_elem: GoDraftNodeId,
        /// Saved `xnest` restored after `}`.
        saved_xnest: ExprNest,
    },
}
