//! Concrete named AST production kinds for Bash (`tree-sitter-bash`).

/// Every concrete named AST production in the Bash grammar.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Node {
    /// Root script file (`program`).
    Program,
    /// ANSI-C quoted string `$'...'` (`ansi_c_string`).
    AnsiCString,
    /// Arithmetic expansion `$(( ... ))` or `$[ ... ]` (`arithmetic_expansion`).
    ArithmeticExpansion,
    /// Indexed or associative array literal `(...)` (`array`).
    Array,
    /// Binary arithmetic or test expression (`binary_expression`).
    BinaryExpression,
    /// Brace expansion `{a..b}` (`brace_expression`).
    BraceExpression,
    /// C-style arithmetic `for ((init; cond; update))` statement (`c_style_for_statement`).
    CStyleForStatement,
    /// Single pattern arm in a `case` statement (`case_item`).
    CaseItem,
    /// `case ... in ... esac` statement (`case_statement`).
    CaseStatement,
    /// Simple command invocation (`command`).
    Command,
    /// Command name wrapper (`command_name`).
    CommandName,
    /// Command substitution `$(...)` or `` `...` `` (`command_substitution`).
    CommandSubstitution,
    /// Braced group `{ ...; }` (`compound_statement`).
    CompoundStatement,
    /// Adjacent juxtaposed word parts (`concatenation`).
    Concatenation,
    /// `declare`, `typeset`, `export`, `readonly`, or `local` declaration (`declaration_command`).
    DeclarationCommand,
    /// Loop body `do ... done` (`do_group`).
    DoGroup,
    /// `elif ... then ...` branch (`elif_clause`).
    ElifClause,
    /// `else ...` branch (`else_clause`).
    ElseClause,
    /// Parameter expansion `${...}` (`expansion`).
    Expansion,
    /// Extended glob pattern `@(...)`, `!(...)`, etc. (`extglob_pattern`).
    ExtglobPattern,
    /// File descriptor number prefix (`file_descriptor`).
    FileDescriptor,
    /// File I/O redirection (`file_redirect`).
    FileRedirect,
    /// `for var in ...; do ... done` loop (`for_statement`).
    ForStatement,
    /// Function definition (`function_definition`).
    FunctionDefinition,
    /// Here-document body container (`heredoc_body`).
    HeredocBody,
    /// Literal text chunk inside a here-document (`heredoc_content`).
    HeredocContent,
    /// Closing delimiter of a here-document (`heredoc_end`).
    HeredocEnd,
    /// Here-document redirection `<<EOF` / `<<-EOF` (`heredoc_redirect`).
    HeredocRedirect,
    /// Opening delimiter of a here-document (`heredoc_start`).
    HeredocStart,
    /// Here-string redirection `<<< word` (`herestring_redirect`).
    HerestringRedirect,
    /// `if ... then ... fi` statement (`if_statement`).
    IfStatement,
    /// Command list joined by `&&` or `||` (`list`).
    List,
    /// Negated pipeline `! cmd` (`negated_command`).
    NegatedCommand,
    /// Numeric literal (`number`).
    Number,
    /// Parenthesized arithmetic or test expression (`parenthesized_expression`).
    ParenthesizedExpression,
    /// Command pipeline `a | b` (`pipeline`).
    Pipeline,
    /// Postfix arithmetic increment/decrement (`postfix_expression`).
    PostfixExpression,
    /// Process substitution `<(...)` or `>(...)` (`process_substitution`).
    ProcessSubstitution,
    /// Single-quoted literal string `'...'` (`raw_string`).
    RawString,
    /// Statement with attached redirections (`redirected_statement`).
    RedirectedStatement,
    /// Unquoted regex operand of `=~` (`regex`).
    Regex,
    /// Unbraced variable expansion `$foo` or `$?` (`simple_expansion`).
    SimpleExpansion,
    /// Special shell parameter (`?`, `@`, `*`, `#`, `-`, `$`, `!`, `0`..`9`) (`special_variable_name`).
    SpecialVariableName,
    /// Double-quoted string `"..."` (`string`).
    String,
    /// Literal text segment inside a double-quoted string (`string_content`).
    StringContent,
    /// Array subscript `arr[idx]` (`subscript`).
    Subscript,
    /// Subshell group `( ... )` (`subshell`).
    Subshell,
    /// Arithmetic ternary expression `cond ? a : b` (`ternary_expression`).
    TernaryExpression,
    /// Conditional expression `[ ... ]`, `[[ ... ]]`, or `(( ... ))` (`test_command`).
    TestCommand,
    /// Test operator (`-z`, `-n`, `-f`, `-eq`, etc.) (`test_operator`).
    TestOperator,
    /// Localized string `$"..."` (`translated_string`).
    TranslatedString,
    /// Unary arithmetic or test expression (`unary_expression`).
    UnaryExpression,
    /// `unset` / `unsetenv` command (`unset_command`).
    UnsetCommand,
    /// Single variable assignment `name=value` (`variable_assignment`).
    VariableAssignment,
    /// Sequence of variable assignments (`variable_assignments`).
    VariableAssignments,
    /// Variable identifier leaf (`variable_name`).
    VariableName,
    /// `while` or `until` loop statement (`while_statement`).
    WhileStatement,
    /// Unquoted shell word (`word`).
    Word,
}
