//! Statement, control-flow, expression, and postfix continuation frames for the Go 1.24 parser.

use crate::parser_frames::{GoStmtListStop, GoSwitchBodyFlavor, GoSwitchGuardCtx};
use crate::syntax::GoField;
use crate::tokens::GoOperator;

/// Block, statement-list, simple-statement, and `if`-statement parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoStmtFrame {
    /// Parse a `{ ... }` `Block`.
    ParseBlock,
    /// Close `Block` after its `StatementList` finishes.
    FinishBlock {
        /// `Block` draft node index.
        block: u32,
        /// `StatementList` draft node index.
        stmt_list: u32,
    },
    /// Parse next statement inside a `StatementList`.
    StmtListNext {
        /// `StatementList` draft node index.
        list: u32,
        /// Last appended statement child.
        last_child: u32,
        /// Delimiter terminating this statement list.
        stop: GoStmtListStop,
    },
    /// Attach completed statement to `StatementList` and enforce separator.
    StmtListAfter {
        /// `StatementList` draft node index.
        list: u32,
        /// Previous last child of `list`.
        last_child: u32,
        /// Delimiter terminating this statement list.
        stop: GoStmtListStop,
    },
    /// Parse one Go `_statement`.
    ParseStmt,
    /// Attach statement body onto `LabeledStatement`.
    FinishLabeled {
        /// `LabeledStatement` draft node index.
        labeled: u32,
        /// `LabelName` child node index.
        label_node: u32,
    },
    /// Wrap single child into `ReturnStatement`, `GoStatement`, `DeferStatement`, or single-spec decl.
    FinishSingleChild {
        /// Enclosing statement or declaration node.
        stmt: u32,
    },
    /// Parse a simple statement.
    ParseSimpleStmt,
    /// Decide simple statement flavor after first expression.
    SimpleAfterFirst {
        /// `ExpressionList` if comma-separated, else `NO_NODE`.
        lhs_list: u32,
        /// Last child of `lhs_list`.
        lhs_last: u32,
    },
    /// Finish `SendStatement` after RHS expression.
    FinishSend {
        /// `SendStatement` draft node index.
        send: u32,
        /// `channel` child node index.
        channel: u32,
    },
    /// Finish `AssignmentStatement` or `ShortVarDeclaration` after RHS `ExpressionList`.
    FinishAssign {
        /// Enclosing assignment or short-var declaration draft node index.
        stmt: u32,
        /// `left` `ExpressionList` child node index.
        lhs: u32,
    },
    /// Handle `if` header after first simple statement.
    IfAfterFirst {
        /// `IfStatement` draft node index.
        if_node: u32,
        /// Saved `xnest` before entering `if` header.
        saved_xnest: i32,
    },
    /// Handle `if` after condition expression.
    IfAfterCond {
        /// `IfStatement` draft node index.
        if_node: u32,
        /// Previous last child of `if_node`.
        last_child: u32,
        /// Saved `xnest` restored before parsing `{ ... }`.
        saved_xnest: i32,
    },
    /// Handle `if` after consequence `Block`.
    IfAfterConsequence {
        /// `IfStatement` draft node index.
        if_node: u32,
        /// Previous last child of `if_node`.
        last_child: u32,
    },
    /// Attach `alternative` onto `IfStatement`.
    IfFinishAlternative {
        /// `IfStatement` draft node index.
        if_node: u32,
        /// Previous last child of `if_node`.
        last_child: u32,
    },
}

/// `for`, `for_clause`, and `range_clause` parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoForFrame {
    /// Handle `for` header after first expression.
    AfterFirstExpr {
        /// `ForStatement` draft node index.
        for_node: u32,
        /// `ExpressionList` if comma-separated, else `NO_NODE`.
        lhs_list: u32,
        /// Last child of `lhs_list`.
        lhs_last: u32,
        /// Saved `xnest` before entering `for` header.
        saved_xnest: i32,
    },
    /// Handle `for` after completing initial simple statement.
    AfterSimple {
        /// `ForStatement` draft node index.
        for_node: u32,
        /// Saved `xnest` before entering `for` header.
        saved_xnest: i32,
    },
    /// Finish `RangeClause` after RHS expression.
    AfterRangeRhs {
        /// `ForStatement` draft node index.
        for_node: u32,
        /// `RangeClause` draft node index.
        range_node: u32,
        /// Previous last child of `range_node`.
        range_last: u32,
        /// Saved `xnest` restored before body.
        saved_xnest: i32,
    },
    /// Handle `ForClause` after optional condition expression.
    ClauseAfterCond {
        /// `ForStatement` draft node index.
        for_node: u32,
        /// `ForClause` draft node index.
        clause: u32,
        /// Previous last child of `clause`.
        clause_last: u32,
        /// Saved `xnest` restored before body.
        saved_xnest: i32,
    },
    /// Handle `ForClause` after optional update simple statement.
    ClauseAfterUpdate {
        /// `ForStatement` draft node index.
        for_node: u32,
        /// `ForClause` draft node index.
        clause: u32,
        /// Previous last child of `clause`.
        clause_last: u32,
        /// Saved `xnest` restored before body.
        saved_xnest: i32,
    },
    /// Attach `body: Block` onto `ForStatement`.
    FinishBody {
        /// `ForStatement` draft node index.
        for_node: u32,
        /// Previous header child of `for_node`.
        last_child: u32,
    },
}

/// `switch`, type-`switch`, and `select` parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoSwitchFrame {
    /// Handle `ExpressionSwitchStatement` after first simple statement.
    ExprAfterFirst {
        /// `ExpressionSwitchStatement` draft node index.
        switch_node: u32,
        /// Saved `xnest` before entering `switch` header.
        saved_xnest: i32,
    },
    /// Handle `ExpressionSwitchStatement` after optional switch value expression.
    ExprAfterVal {
        /// `ExpressionSwitchStatement` draft node index.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        last_child: u32,
        /// Saved `xnest` restored before `{`.
        saved_xnest: i32,
    },
    /// Handle `TypeSwitchStatement` after optional `initializer;`.
    TypeAfterInit {
        /// `TypeSwitchStatement` draft node index.
        switch_node: u32,
        /// Saved `xnest` before entering `switch` header.
        saved_xnest: i32,
    },
    /// Handle `TypeSwitchStatement` after `value` expression before `.(type)`.
    TypeAfterVal {
        /// `TypeSwitchStatement` draft node index.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        last_child: u32,
        /// Saved `xnest` restored before `{`.
        saved_xnest: i32,
        /// Saved `GoSwitchGuardCtx` restored after `.(type)`.
        saved_guard: GoSwitchGuardCtx,
    },
    /// Parse next `case` or `default` clause inside `switch` or `select`.
    CaseNext {
        /// Enclosing switch or select draft node index.
        switch_node: u32,
        /// Last appended case child.
        last_child: u32,
        /// Which switch/select construct is active.
        flavor: GoSwitchBodyFlavor,
    },
    /// Finish `ExpressionCase` header after value `ExpressionList`.
    ExprCaseAfterVal {
        /// `ExpressionCase` draft node index.
        case_node: u32,
        /// Enclosing `ExpressionSwitchStatement`.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        switch_last: u32,
    },
    /// Parse next comma-separated `_type` inside `TypeCase`.
    TypeCaseNextType {
        /// `TypeCase` draft node index.
        case_node: u32,
        /// Last appended `type` child.
        last_child: u32,
        /// Enclosing `TypeSwitchStatement`.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        switch_last: u32,
    },
    /// Attach parsed `_type` to `TypeCase`.
    TypeCaseAfterType {
        /// `TypeCase` draft node index.
        case_node: u32,
        /// Previous last child of `case_node`.
        last_child: u32,
        /// Enclosing `TypeSwitchStatement`.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        switch_last: u32,
    },
    /// Handle `CommunicationCase` after first expression.
    CommCaseAfterFirst {
        /// `CommunicationCase` draft node index.
        case_node: u32,
        /// `ExpressionList` if comma-separated, else `NO_NODE`.
        lhs_list: u32,
        /// Last child of `lhs_list`.
        lhs_last: u32,
        /// Enclosing `SelectStatement`.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        switch_last: u32,
    },
    /// Finish `SendStatement` or `ReceiveStatement` RHS inside `CommunicationCase`.
    CommCaseAfterRhs {
        /// `CommunicationCase` draft node index.
        case_node: u32,
        /// `SendStatement` or `ReceiveStatement` draft node index.
        comm: u32,
        /// Previous last child of `comm`.
        comm_last: u32,
        /// Field role for the RHS expression.
        rhs_role: GoField,
        /// Enclosing `SelectStatement`.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        switch_last: u32,
    },
    /// Finish a `case`/`default` clause after its optional `StatementList`.
    CaseFinishBody {
        /// Case draft node index.
        case_node: u32,
        /// Previous last child of `case_node`.
        last_child: u32,
        /// `StatementList` draft node index.
        stmt_list: u32,
        /// Enclosing switch/select node.
        switch_node: u32,
        /// Previous last child of `switch_node`.
        switch_last: u32,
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
        list: u32,
        /// Previous last child of `list`.
        last_child: u32,
    },
    /// Parse an expression with minimum binary precedence `min_prec`.
    Parse {
        /// Minimum binary operator precedence to consume.
        min_prec: u8,
    },
    /// Parse a prefix/primary expression.
    ParsePrefix,
    /// Continue Pratt binary infix loop at `min_prec`.
    Infix {
        /// Minimum binary operator precedence to consume.
        min_prec: u8,
    },
    /// Wrap parsed RHS with `lhs` into `BinaryExpression`.
    FinishBinary {
        /// Left operand draft node index.
        lhs: u32,
        /// Binary operator token.
        op: GoOperator,
    },
    /// Wrap parsed operand into `UnaryExpression`.
    FinishUnary {
        /// Start byte offset of the unary operator.
        start: u32,
        /// Unary operator token.
        op: GoOperator,
    },
    /// Run iterative postfix loop (`.`, `[`, `(`, `{`) on top expression.
    Postfix,
    /// Finish `ParenthesizedExpression` after inner expression.
    FinishParen {
        /// Start byte offset of `(`.
        start: u32,
        /// Saved `xnest` restored after `)`.
        saved_xnest: i32,
    },
    /// Finish `TypeAssertionExpression` after asserted `_type`.
    FinishTypeAssertion {
        /// Receiver operand draft node index.
        operand: u32,
        /// Saved `xnest` restored after `)`.
        saved_xnest: i32,
    },
}

/// Call, conversion, index, slice, instantiation, and composite-literal parser frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum GoPostfixFrame {
    /// Finish `CallExpression` with generic `TypeArguments`.
    CallAfterTypeArgs {
        /// Function operand draft node index.
        func: u32,
    },
    /// Parse `ArgumentList` (`(...)`) and attach to `CallExpression`.
    CallArgNext {
        /// `CallExpression` draft node index.
        call: u32,
        /// Previous last child of `call`.
        call_last: u32,
        /// `ArgumentList` draft node index.
        args: u32,
        /// Last appended argument child.
        args_last: u32,
        /// Saved `xnest` restored after `)`.
        saved_xnest: i32,
    },
    /// Attach one argument onto `ArgumentList`.
    CallArgAfter {
        /// `CallExpression` draft node index.
        call: u32,
        /// Previous last child of `call`.
        call_last: u32,
        /// `ArgumentList` draft node index.
        args: u32,
        /// Previous last child of `args`.
        args_last: u32,
        /// Saved `xnest` restored after `)`.
        saved_xnest: i32,
    },
    /// Finish `TypeConversionExpression` (`T(x)` or `T(x,)`).
    FinishTypeConversion {
        /// Conversion target type draft node index.
        ty: u32,
        /// Saved `xnest` restored after `)`.
        saved_xnest: i32,
    },
    /// Finish `IndexExpression` (`a[i]`).
    FinishIndex {
        /// Indexed operand draft node index.
        operand: u32,
        /// Saved `xnest` restored after `]`.
        saved_xnest: i32,
    },
    /// Continue `SliceExpression` after optional `start`.
    SliceAfterStart {
        /// `SliceExpression` draft node index.
        slice: u32,
        /// Last child of `slice`.
        last_child: u32,
        /// Saved `xnest` restored after `]`.
        saved_xnest: i32,
    },
    /// Continue `SliceExpression` after optional `end`.
    SliceAfterEnd {
        /// `SliceExpression` draft node index.
        slice: u32,
        /// Previous last child of `slice`.
        last_child: u32,
        /// Saved `xnest` restored after `]`.
        saved_xnest: i32,
    },
    /// Finish 3-index `SliceExpression` after `capacity`.
    SliceAfterCap {
        /// `SliceExpression` draft node index.
        slice: u32,
        /// Previous last child of `slice`.
        last_child: u32,
        /// Saved `xnest` restored after `]`.
        saved_xnest: i32,
    },
    /// Parse next `_type` inside `TypeInstantiationExpression`.
    TypeInstNext {
        /// `TypeInstantiationExpression` draft node index.
        inst: u32,
        /// Last appended child of `inst`.
        last_child: u32,
        /// Saved `xnest` restored after `]`.
        saved_xnest: i32,
    },
    /// Attach one `_type` argument onto `TypeInstantiationExpression`.
    TypeInstAfter {
        /// `TypeInstantiationExpression` draft node index.
        inst: u32,
        /// Previous last child of `inst`.
        last_child: u32,
        /// Saved `xnest` restored after `]`.
        saved_xnest: i32,
    },
    /// Finish `GenericType` in expression position before `{...}`.
    GenericAfterArgs {
        /// Converted base type (`TypeIdentifier` or `QualifiedType`).
        base: u32,
    },
    /// Attach `body: LiteralValue` onto `CompositeLiteral`.
    FinishCompositeLit {
        /// Composite literal type draft node index.
        ty: u32,
    },
    /// Parse `{ ... }` `LiteralValue`.
    ParseLiteralValue,
    /// Parse next element inside `LiteralValue`.
    LitValNext {
        /// `LiteralValue` draft node index.
        lit: u32,
        /// Last appended element child.
        last_child: u32,
        /// Saved `xnest` restored after `}`.
        saved_xnest: i32,
    },
    /// Wrap parsed item in `LiteralElement`, check for `:`, and continue `LiteralValue`.
    LitValAfterFirst {
        /// `LiteralValue` draft node index.
        lit: u32,
        /// Previous last child of `lit`.
        last_child: u32,
        /// Saved `xnest` restored after `}`.
        saved_xnest: i32,
    },
    /// Finish `KeyedElement` after parsing value item.
    LitValAfterKeyedVal {
        /// `LiteralValue` draft node index.
        lit: u32,
        /// Previous last child of `lit`.
        last_child: u32,
        /// `KeyedElement` draft node index.
        keyed: u32,
        /// `key: LiteralElement` draft node index.
        key_elem: u32,
        /// Saved `xnest` restored after `}`.
        saved_xnest: i32,
    },
}
