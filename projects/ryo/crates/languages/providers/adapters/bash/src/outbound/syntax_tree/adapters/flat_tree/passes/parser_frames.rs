//! Closed typed continuation frames and mode enums for the strictly iterative O(1)-stack Bash parser.

use super::super::types::{BashBytePos, ItemCount, NodeIdx, PrecLevel, SliceIdx, SourcePos};
use crate::domain::labels::types::Field;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Stop delimiter terminating a statement list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StmtStop {
    /// End of file (`Program`).
    Eof,
    /// Closing `)` (`Subshell`, `CommandSubstitution`, `ProcessSubstitution`).
    RParen,
    /// Closing `` ` `` (`CommandSubstitution` backtick).
    Backtick,
    /// Closing `}` (`CompoundStatement`).
    RBrace,
    /// `then` keyword (`if`/`elif` condition).
    Then,
    /// `elif`, `else`, or `fi` keyword (`if`/`elif` body).
    ElifElseFi,
    /// `fi` keyword (`else` body).
    Fi,
    /// `do` keyword (`while`/`until` condition).
    Do,
    /// `done` keyword (`do ... done`).
    Done,
    /// `;;`, `;&`, `;;&`, or `esac` (`case_item` body).
    CaseItemEnd,
}

/// Context restricting which characters terminate an unquoted word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WordContext {
    /// Normal command word or argument.
    Normal,
    /// Right-hand side of a variable assignment (`name=value`).
    AssignRhs,
    /// Inside an array literal `(...)`.
    ArrayElem,
    /// Inside `${...}` parameter expansion value (stops at `}`).
    ExpansionVal,
    /// Inside `${var/pat/rep}` replacement (stops at `}`).
    ExpansionRep,
    /// Inside `case` pattern (stops at `)` or `|`).
    CasePattern,
    /// Inside `[ ... ]` test command.
    SingleTest,
    /// Inside `[[ ... ]]` test command.
    DoubleTest,
    /// Inside an array subscript `[key]` (stops at unquoted `]`).
    SubscriptKey,
}

/// Whether a statement list requires at least one statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StmtListReq {
    /// Empty statement list is permitted.
    AllowEmpty,
    /// At least one statement must be present before the stop delimiter.
    NonEmpty,
}

/// Whether an assignment LHS subscript has an index expression pushed on `parser.frames`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssignSubscriptIndex {
    /// Empty `[]` subscript.
    Empty,
    /// Non-empty `[idx]` subscript whose expression frame was pushed.
    Present,
}

/// Delimiter style of an arithmetic expansion (`$((...))` vs legacy `$[...]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArithExpStyle {
    /// Standard POSIX `$(( expr ))`.
    DoubleParen,
    /// Legacy Bash `$[ expr ]`.
    LegacyBracket,
}

/// Style of a command substitution (`$(...)`, `` `...` ``, or `` $`...` ``).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CmdSubstStyle {
    /// Modern `$( ... )`.
    DollarParen,
    /// Legacy backtick `` ` ... ` ``.
    Backtick,
    /// Korn/Bash `` $` ... ` ``.
    DollarBacktick,
}

/// Style of a conditional test command (`[ ... ]` vs `[[ ... ]]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestStyle {
    /// POSIX `[ ... ]`.
    SingleBracket,
    /// Bash `[[ ... ]]`.
    DoubleBracket,
}

/// Context terminating an arithmetic expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArithStop {
    /// Terminated by `))` (`$(( ... ))` or `(( ... ))`).
    DoubleRParen,
    /// Terminated by `]` (`$[ ... ]` or `arr[idx]`).
    RBracket,
    /// Terminated by `;` or `))` (`for (( init; cond; update ))`).
    CForSemiOrClose,
    /// Terminated by `:` or `}` (`${var:off:len}`).
    ExpansionColonOrBrace,
    /// Terminated by `)` (parenthesized sub-expression).
    RParen,
}

/// Pending binary operator on the arithmetic/test precedence stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExprBinOp {
    /// Arithmetic or test binary token operator.
    Tok {
        /// Vocabulary token kind.
        kind: Token,
        /// Inclusive byte start.
        start: BashBytePos,
        /// Exclusive byte end.
        end: BashBytePos,
    },
    /// Test operator node (`-eq`, `-ne`, `-lt`, `-le`, `-gt`, `-ge`, `-nt`, older-than, `-ef`).
    TestOp {
        /// Draft index of the `Node::TestOperator` child.
        node: NodeIdx,
        /// Inclusive byte start.
        start: BashBytePos,
        /// Exclusive byte end.
        end: BashBytePos,
    },
}

/// Pending unary prefix operator in arithmetic or test expression parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExprUnaryOp {
    /// Token prefix operator (`+`, `-`, `~`, `!`, `++`, `--`).
    Tok {
        /// Vocabulary token kind.
        kind: Token,
        /// Inclusive byte start.
        start: BashBytePos,
        /// Exclusive byte end.
        end: BashBytePos,
    },
    /// Test unary operator (`-f`, `-z`, `-n`, etc.).
    TestOp {
        /// Draft index of `Node::TestOperator`.
        node: NodeIdx,
        /// Inclusive byte start.
        start: BashBytePos,
        /// Exclusive byte end.
        end: BashBytePos,
    },
}

/// Phase inside `for` / `select` statement parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ForPhase {
    /// Parsing `in word1 word2 ...` values.
    Values,
    /// Expecting `do ... done` body.
    Body,
}

/// Phase inside `for (( init; cond; update ))` C-style loop parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CForPhase {
    /// Initializer comma-separated expressions before first `;`.
    Init,
    /// Condition comma-separated expressions before second `;`.
    Cond,
    /// Update comma-separated expressions before `))`.
    Update,
    /// Body (`do ... done` or `{ ...; }`).
    Body,
}

/// Phase inside `case word in ... esac` parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CasePhase {
    /// Attach parsed subject word, then expect `in`.
    ExpectIn,
    /// Subject already attached; skip whitespace/newlines and expect `in`.
    ExpectInKeyword,
    /// Parsing zero or more `case_item`s until `esac`.
    Items,
}

/// Phase inside `${ ... }` parameter expansion parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExpandPhase {
    /// After reading target variable/subscript; inspect optional operator or `}`.
    AfterTarget,
    /// After reading expansion operand value; expect `}`.
    ExpectClose,
    /// Inside `${var/pat/rep}` after pattern; expect optional `/rep` and `}`.
    AfterSlashPat,
    /// Inside `${var:off:len}` after offset; expect optional `:len` and `}`.
    AfterSliceOff,
    /// Inside `${var:off:len}` after length; expect `}`.
    AfterSliceLen,
}

/// Mode of a simple command, declaration command, or unset command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SimpleCmdKind {
    /// Regular simple command.
    Simple,
    /// `declare`, `typeset`, `export`, `readonly`, `local`.
    Declaration,
    /// `unset`, `unsetenv`.
    Unset,
}

/// Active state of an in-progress simple, declaration, or unset command.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SimpleCmdState {
    /// Draft index of the working command/declaration/unset node, or `NONE_NODE` until first body item.
    pub(crate) cmd_node: NodeIdx,
    /// Optional draft index of `Node::RedirectedStatement`, or `NONE_NODE`.
    pub(crate) redir_stmt: NodeIdx,
    /// Simple vs declaration vs unset mode.
    pub(crate) kind: SimpleCmdKind,
    /// Whether a `CommandName` has been seen yet.
    pub(crate) saw_name: Flag,
    /// Number of leading `VariableAssignment`s.
    pub(crate) assign_count: ItemCount,
    /// First `VariableAssignment` draft index.
    pub(crate) first_assign: NodeIdx,
    /// Enclosing statement stop delimiter.
    pub(crate) stop: StmtStop,
}

/// Statement, list, pipeline, simple command, assignment, and redirection frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CmdFrame {
    /// Parse a sequence of statements until `stop` and attach each to `parent` with `field`.
    StmtList {
        /// Draft index of owning container node.
        parent: NodeIdx,
        /// Stop delimiter for this statement list.
        stop: StmtStop,
        /// Incoming field role for each parsed statement.
        field: Field,
        /// Whether at least one statement is required.
        req: StmtListReq,
        /// Number of statements attached so far.
        count: ItemCount,
    },
    /// Attach completed statement from `values` onto `parent` and continue `StmtList`.
    StmtListAfter {
        /// Draft index of owning container node.
        parent: NodeIdx,
        /// Stop delimiter for this statement list.
        stop: StmtStop,
        /// Incoming field role for each parsed statement.
        field: Field,
        /// Number of statements attached so far.
        count: ItemCount,
    },
    /// Parse a single `&&` / `||` command list.
    ParseList {
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Check for `&&` or `||` following a completed LHS pipeline/list.
    ListTail {
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Join completed RHS onto LHS with `&&` or `||` to form a left-associative `Node::List`.
    ListJoin {
        /// Draft index of LHS node.
        lhs: NodeIdx,
        /// `Token::AndAnd` or `Token::OrOr`.
        op_tok: Token,
        /// Operator start byte offset.
        op_start: BashBytePos,
        /// Operator end byte offset.
        op_end: BashBytePos,
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Parse a pipeline `cmd1 | cmd2 |& cmd3`.
    ParsePipeline {
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Check for `|` or `|&` following a pipeline element.
    PipelineTail {
        /// Draft index of active `Node::Pipeline`, or `NONE_NODE`.
        pipe_node: NodeIdx,
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Parse one command, compound command, assignment, test, or negated command.
    ParseCommand {
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Wrap completed command in `Node::NegatedCommand`.
    FinishNegated {
        /// Byte start of `!`.
        bang_start: BashBytePos,
        /// Byte end of `!`.
        bang_end: BashBytePos,
    },
    /// Optionally wrap completed compound command in `Node::RedirectedStatement`.
    MaybeTrailingRedirects {
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Continue parsing trailing redirections on `redir_stmt`.
    TrailingRedirectsLoop {
        /// Draft index of `Node::RedirectedStatement`.
        redir_stmt: NodeIdx,
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Continue parsing one simple, declaration, or unset command iteratively.
    SimpleCmdLoop(SimpleCmdState),
    /// Attach completed word/argument to `SimpleCmdLoop`.
    SimpleCmdAfterArg(SimpleCmdState),
    /// Finish a `VariableAssignment` after its RHS value word/array completes.
    FinishAssign {
        /// Draft index of `Node::VariableAssignment`.
        assign_node: NodeIdx,
    },
    /// Finish a `Subscript` after its index expression completes.
    FinishSubscript {
        /// Draft index of `Node::Subscript`.
        sub_node: NodeIdx,
    },
    /// Finish an assignment LHS `Subscript` (`arr[idx]=rhs`), consuming `]`, `=`/`+=`, and RHS.
    FinishAssignSubscript {
        /// Draft index of `Node::VariableAssignment`.
        assign_node: NodeIdx,
        /// Draft index of `Node::Subscript`.
        sub_node: NodeIdx,
        /// Whether an index expression was pushed for parsing.
        index_state: AssignSubscriptIndex,
    },
    /// Skip whitespace, comments, and newlines, pausing to flush any pending here-documents.
    SkipWsAndNewlines,
    /// Flush pending here-document bodies from the active queue floor iteratively.
    FlushHeredocs,
    /// Resume flushing pending here-document bodies starting at queue index `next`.
    FlushHeredocsFrom {
        /// Next pending here-document index in `parser.heredocs`.
        next: SliceIdx,
    },
    /// Finish an `Array` literal `( elem1 elem2 ... )`.
    ArrayLoop {
        /// Draft index of `Node::Array`.
        arr_node: NodeIdx,
    },
    /// Attach one array element and resume `ArrayLoop`.
    ArrayAfterElem {
        /// Draft index of `Node::Array`.
        arr_node: NodeIdx,
    },
    /// Finish a `FileRedirect` or `HerestringRedirect` after its destination word completes.
    FinishRedirectDest {
        /// Draft index of `Node::FileRedirect` or `Node::HerestringRedirect`.
        redir_node: NodeIdx,
        /// Field to assign to the completed destination.
        field: Field,
    },
}

/// Compound statement continuation frames (`if`, `while`, `for`, `case`, `function`, `{ }`, `(( ))`, `( )`, `[ ]`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum CompoundFrame {
    /// Finish a `Subshell` `( ... )` expecting closing `)`.
    FinishSubshell {
        /// Draft index of `Node::Subshell`.
        node: NodeIdx,
    },
    /// Finish a braced `CompoundStatement` `{ ...; }` expecting closing `}`.
    FinishBraceGroup {
        /// Draft index of `Node::CompoundStatement`.
        node: NodeIdx,
    },
    /// Continue parsing `(( expr, ... ))` arithmetic `CompoundStatement`.
    ArithCmdLoop {
        /// Draft index of `Node::CompoundStatement`.
        node: NodeIdx,
    },
    /// Continue parsing `if ... then ... elif ... else ... fi`.
    IfAfterCond {
        /// Draft index of `Node::IfStatement`.
        if_node: NodeIdx,
    },
    /// Continue after `if` or `elif` body, checking for `elif`, `else`, or `fi`.
    IfAfterBody {
        /// Draft index of `Node::IfStatement`.
        if_node: NodeIdx,
        /// Draft index of active `Node::ElifClause`, or `NONE_NODE`.
        elif_node: NodeIdx,
    },
    /// Continue after `elif` condition, expecting `then`.
    ElifAfterCond {
        /// Draft index of `Node::IfStatement`.
        if_node: NodeIdx,
        /// Draft index of `Node::ElifClause`.
        elif_node: NodeIdx,
    },
    /// Finish `else` clause expecting `fi`.
    IfAfterElse {
        /// Draft index of `Node::IfStatement`.
        if_node: NodeIdx,
        /// Draft index of `Node::ElseClause`.
        else_node: NodeIdx,
    },
    /// Continue `while` / `until` after condition, expecting `do ... done`.
    WhileAfterCond {
        /// Draft index of `Node::WhileStatement`.
        while_node: NodeIdx,
    },
    /// Finish `do ... done` group expecting `done`.
    FinishDoGroup {
        /// Draft index of `Node::DoGroup`.
        do_node: NodeIdx,
        /// Enclosing loop node.
        loop_node: NodeIdx,
    },
    /// Continue `for var in ...; do ... done`.
    ForLoop {
        /// Draft index of `Node::ForStatement`.
        for_node: NodeIdx,
        /// Current phase (`Values` or `Body`).
        phase: ForPhase,
    },
    /// Attach one `for` value word and resume `ForLoop`.
    ForAfterVal {
        /// Draft index of `Node::ForStatement`.
        for_node: NodeIdx,
    },
    /// Continue C-style `for (( init; cond; update )) body`.
    CForLoop {
        /// Draft index of `Node::CStyleForStatement`.
        for_node: NodeIdx,
        /// Current phase (`Init`, `Cond`, `Update`, `Body`).
        phase: CForPhase,
    },
    /// Attach one C-style `for` expression or body and resume `CForLoop`.
    CForAfterPart {
        /// Draft index of `Node::CStyleForStatement`.
        for_node: NodeIdx,
        /// Phase whose expression/body just completed.
        phase: CForPhase,
    },
    /// Continue `case word in ... esac`.
    CaseLoop {
        /// Draft index of `Node::CaseStatement`.
        case_node: NodeIdx,
        /// Current phase (`ExpectIn` or `Items`).
        phase: CasePhase,
    },
    /// Finish one `case_item` body terminator (`;;`, `;&`, `;;&`, or implicit before `esac`).
    CaseItemAfterBody {
        /// Draft index of `Node::CaseStatement`.
        case_node: NodeIdx,
        /// Draft index of `Node::CaseItem`.
        item_node: NodeIdx,
    },
    /// Attach completed `case` pattern word and continue patterns or body.
    CaseItemAfterPat {
        /// Draft index of `Node::CaseStatement`.
        case_node: NodeIdx,
        /// Draft index of `Node::CaseItem`.
        item_node: NodeIdx,
    },
    /// Finish `function_definition` after its body command completes.
    FinishFunction {
        /// Draft index of `Node::FunctionDefinition`.
        fn_node: NodeIdx,
        /// Enclosing statement stop delimiter.
        stop: StmtStop,
    },
    /// Finish `test_command` (`[ ... ]` or `[[ ... ]]`) after its inner expression completes.
    FinishTestCommand {
        /// Draft index of `Node::TestCommand`.
        test_node: NodeIdx,
        /// Single vs double bracket style.
        style: TestStyle,
    },
}

/// Saved outer parser state restored when an unquoted here-document body completes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HeredocFinishState {
    /// Draft index of owning `Node::HeredocRedirect`.
    pub(crate) redir_node: NodeIdx,
    /// Start byte offset of closing delimiter line (valid when `found_end == Flag::Raised`).
    pub(crate) end_delim_start: BashBytePos,
    /// Exclusive end byte offset of closing delimiter line.
    pub(crate) end_delim_end: BashBytePos,
    /// Whether a closing delimiter line was found before EOF.
    pub(crate) found_end: Flag,
    /// Byte position to resume parsing immediately after the closing delimiter line.
    pub(crate) resume_pos: SourcePos,
    /// Saved outer `parser.bytes.len()` before slicing to `body_end`.
    pub(crate) saved_bytes_len: SourcePos,
    /// Saved outer `parser.heredoc_floor` before entering nested heredoc body.
    pub(crate) saved_heredoc_floor: SliceIdx,
    /// First pending redirect after this body in the outer queue.
    pub(crate) next_heredoc: SliceIdx,
}

/// Word, string, expansion, and command/process substitution frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum WordFrame {
    /// Parse a word (possibly `Concatenation` of multiple adjacent parts).
    ParseWord {
        /// Word termination context.
        context: WordContext,
    },
    /// Continue collecting adjacent word parts into a single word or `Concatenation`.
    WordLoop {
        /// Draft index of first part (`NONE_NODE` before first part).
        first_part: NodeIdx,
        /// Draft index of `Node::Concatenation` (`NONE_NODE` until second part arrives).
        concat_node: NodeIdx,
        /// Word termination context.
        context: WordContext,
    },
    /// Continue parsing a double-quoted string `"..."` until closing `"`.
    DoubleStringLoop {
        /// Draft index of `Node::String`.
        str_node: NodeIdx,
    },
    /// Attach completed interpolation inside `"..."` and resume `DoubleStringLoop`.
    DoubleStringAfterInterp {
        /// Draft index of `Node::String`.
        str_node: NodeIdx,
    },
    /// Finish `TranslatedString` `$"..."` or prefixed numeric expansion after inner node completes.
    FinishWrappedChild {
        /// Draft index of outer node.
        outer_node: NodeIdx,
    },
    /// Finish `CommandSubstitution` (`$(...)`, `` `...` ``, `` $`...` ``).
    FinishCmdSubst {
        /// Draft index of `Node::CommandSubstitution`.
        subst_node: NodeIdx,
        /// Opening style determining expected closing delimiter.
        style: CmdSubstStyle,
    },
    /// Finish `ProcessSubstitution` (`<(...)` or `>(...)`).
    FinishProcSubst {
        /// Draft index of `Node::ProcessSubstitution`.
        proc_node: NodeIdx,
    },
    /// Continue `${ ... }` parameter expansion parsing.
    ExpandLoop {
        /// Draft index of `Node::Expansion`.
        exp_node: NodeIdx,
        /// Current phase inside `${...}`.
        phase: ExpandPhase,
    },
    /// Continue `$(( expr, ... ))` or `$[ expr ]` arithmetic expansion parsing.
    ArithExpLoop {
        /// Draft index of `Node::ArithmeticExpansion`.
        exp_node: NodeIdx,
        /// Opening delimiter style (`$((...))` vs `$[...]`).
        style: ArithExpStyle,
    },
    /// Continue scanning an unquoted here-document body for literal chunks and expansions.
    HeredocBodyLoop {
        /// Draft index of `Node::HeredocBody`.
        body_node: NodeIdx,
        /// Exclusive byte end of the here-document body.
        body_end: SourcePos,
    },
    /// Attach one completed expansion inside an unquoted here-document and resume `HeredocBodyLoop`.
    HeredocBodyAfterInterp {
        /// Draft index of `Node::HeredocBody`.
        body_node: NodeIdx,
        /// Exclusive byte end of the here-document body.
        body_end: SourcePos,
    },
    /// Restore outer byte bounds and attach `HeredocEnd` after an unquoted here-document completes.
    FinishHeredocBody(HeredocFinishState),
}

/// Arithmetic expression precedence-climbing frames.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ArithFrame {
    /// Parse an arithmetic expression iteratively with explicit precedence climbing.
    Parse {
        /// Stop delimiter for this arithmetic expression.
        stop: ArithStop,
        /// Minimum operator precedence to bind (`1` at entry).
        min_prec: PrecLevel,
    },
    /// Wrap completed arithmetic operand in a `UnaryExpression`.
    FinishUnary {
        /// Unary prefix operator.
        op: ExprUnaryOp,
    },
    /// Check for postfix `++`/`--`, binary operators, or `? ... : ...` ternary after LHS.
    AfterLhs {
        /// Stop delimiter.
        stop: ArithStop,
        /// Minimum operator precedence to bind.
        min_prec: PrecLevel,
    },
    /// Combine completed RHS with LHS and `op` into `Node::BinaryExpression`.
    FinishBinary {
        /// Draft index of LHS expression.
        lhs: NodeIdx,
        /// Binary operator descriptor.
        op: ExprBinOp,
        /// Stop delimiter.
        stop: ArithStop,
        /// Outer minimum precedence.
        min_prec: PrecLevel,
    },
    /// After `? consequence` of ternary; expect `:` and parse alternative.
    TernaryColon {
        /// Draft index of condition expression.
        cond: NodeIdx,
        /// Stop delimiter.
        stop: ArithStop,
        /// Outer minimum precedence.
        min_prec: PrecLevel,
    },
    /// After `: alternative` of ternary; build `Node::TernaryExpression`.
    TernaryFinish {
        /// Draft index of condition expression.
        cond: NodeIdx,
        /// Draft index of consequence expression.
        cons: NodeIdx,
        /// Stop delimiter.
        stop: ArithStop,
        /// Outer minimum precedence.
        min_prec: PrecLevel,
    },
    /// Finish parenthesized arithmetic expression `( expr )`.
    FinishParen {
        /// Start byte offset of `(`.
        open_start: BashBytePos,
    },
}

/// Test expression precedence-climbing frames for `[ ... ]` and `[[ ... ]]`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TestFrame {
    /// Parse a test expression inside `[ ... ]` or `[[ ... ]]`.
    Parse {
        /// Single vs double bracket style.
        style: TestStyle,
        /// Minimum precedence (`1` at entry).
        min_prec: PrecLevel,
    },
    /// Wrap completed test operand in `Node::UnaryExpression`.
    FinishUnary {
        /// Prefix operator (`!` or `TestOperator`).
        op: ExprUnaryOp,
    },
    /// Check for binary test operator (`&&`, `||`, `-a`, `-o`, `=`, `==`, `!=`, `=~`, `-eq`, etc.).
    AfterLhs {
        /// Single vs double bracket style.
        style: TestStyle,
        /// Minimum precedence.
        min_prec: PrecLevel,
    },
    /// Combine completed test RHS with LHS into `Node::BinaryExpression`.
    FinishBinary {
        /// Draft index of LHS expression.
        lhs: NodeIdx,
        /// Binary operator descriptor.
        op: ExprBinOp,
        /// Single vs double bracket style.
        style: TestStyle,
        /// Outer minimum precedence.
        min_prec: PrecLevel,
    },
    /// Finish parenthesized test expression `( expr )` or `\( expr \)`.
    FinishParen {
        /// Start byte offset of opening paren.
        open_start: BashBytePos,
        /// Single vs double bracket style.
        style: TestStyle,
    },
}

/// Top-level iterative continuation frame dispatched exhaustively across parser submodules.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ParseFrame {
    /// Statement, command, assignment, and redirection frame.
    Cmd(CmdFrame),
    /// Compound command frame.
    Compound(CompoundFrame),
    /// Word, string, expansion, and substitution frame.
    Word(WordFrame),
    /// Arithmetic expression frame.
    Arith(ArithFrame),
    /// Conditional test expression frame.
    Test(TestFrame),
}
