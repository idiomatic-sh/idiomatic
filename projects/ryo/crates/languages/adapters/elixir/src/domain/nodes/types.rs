//! Concrete named AST production kinds for Elixir (`tree-sitter-elixir`).

/// Every concrete named AST production in the Elixir grammar.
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
    /// Root source file (`source`).
    Source,
    /// Access subscript expression `a[b]` (`access_call`).
    AccessCall,
    /// `after` clause block inside `do_block` (`after_block`).
    AfterBlock,
    /// Module alias identifier `Foo` or `Foo.Bar` (`alias`).
    Alias,
    /// Anonymous function `fn ... end` (`anonymous_function`).
    AnonymousFunction,
    /// Call or stab-clause argument list (`arguments`).
    Arguments,
    /// Unquoted atom literal `:ok` (`atom`).
    Atom,
    /// Binary operator expression (`binary_operator`).
    BinaryOperator,
    /// Bitstring literal or pattern `<<...>>` (`bitstring`).
    Bitstring,
    /// Parenthesized expression or stab block `(...)` (`block`).
    Block,
    /// Stab-clause right-hand body (`body`).
    Body,
    /// Boolean literal `true` or `false` (`boolean`).
    Boolean,
    /// Local, remote, anonymous, or chained call (`call`).
    Call,
    /// `catch` clause block inside `do_block` (`catch_block`).
    CatchBlock,
    /// Character codepoint literal `?a` (`char`).
    Char,
    /// Single-quoted charlist or heredoc (`charlist`).
    Charlist,
    /// `do ... end` block attached to a call (`do_block`).
    DoBlock,
    /// Dot access, remote call target, or alias tuple `a.b` (`dot`).
    Dot,
    /// `else` clause block inside `do_block` (`else_block`).
    ElseBlock,
    /// Escape sequence inside a quoted literal (`escape_sequence`).
    EscapeSequence,
    /// Floating-point literal (`float`).
    Float,
    /// Lowercase or underscore identifier (`identifier`).
    Identifier,
    /// Integer literal (`integer`).
    Integer,
    /// String/sigil interpolation `#{...}` (`interpolation`).
    Interpolation,
    /// Unquoted keyword key `foo:` (`keyword`).
    Keyword,
    /// Keyword list container (`keywords`).
    Keywords,
    /// List literal or pattern `[...]` (`list`).
    List,
    /// Map or struct literal `%...{...}` (`map`).
    Map,
    /// Entries container inside a map or struct (`map_content`).
    MapContent,
    /// Nil literal `nil` (`nil`).
    Nil,
    /// Operator used as an identifier (`operator_identifier`).
    OperatorIdentifier,
    /// Single keyword `key: value` pair (`pair`).
    Pair,
    /// Quoted atom literal `:"..."` (`quoted_atom`).
    QuotedAtom,
    /// Literal text chunk inside a quoted literal or sigil (`quoted_content`).
    QuotedContent,
    /// Quoted keyword key `"foo":` (`quoted_keyword`).
    QuotedKeyword,
    /// `rescue` clause block inside `do_block` (`rescue_block`).
    RescueBlock,
    /// Sigil literal `~r/.../` (`sigil`).
    Sigil,
    /// Trailing sigil modifiers (`sigil_modifiers`).
    SigilModifiers,
    /// Leading sigil name (`sigil_name`).
    SigilName,
    /// Arrow clause `args -> body` (`stab_clause`).
    StabClause,
    /// Double-quoted string or heredoc (`string`).
    String,
    /// Struct module name inside `%Mod{...}` (`struct`).
    Struct,
    /// Tuple literal or pattern `{...}` (`tuple`).
    Tuple,
    /// Unary operator expression (`unary_operator`).
    UnaryOperator,
}
