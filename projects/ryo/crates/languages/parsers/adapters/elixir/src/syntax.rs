//! Compact 1-byte Elixir AST node kinds, structural field roles, flags, comments, and parse summary.

use crate::operators::ElixirOperator;
use crate::tokens::{ElixirTokenKind, ElixirTokenMask};
use ryo_parser::{FlatNode, LeafClass, SourceOffset};

/// Closed 1-byte binary flag avoiding bare `bool` in production parser APIs and internals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirFlag {
    /// Condition is absent or false.
    No,
    /// Condition is present or true.
    Yes,
}

/// Whether any whitespace trivia byte was skipped while lexing an Elixir source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirWhitespacePresence {
    /// No whitespace trivia bytes appeared in the source text.
    Absent,
    /// At least one whitespace trivia byte appeared in the source text.
    Present,
}

/// Compact 1-byte Elixir AST production kind (`44` variants) stored inside [`FlatNode<ElixirNodeKind, ElixirField>`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirNodeKind {
    /// Root source file (`source`).
    Source = 0,
    /// Access subscript expression `a[b]` (`access_call`).
    AccessCall = 1,
    /// `after` clause block inside `do_block` (`after_block`).
    AfterBlock = 2,
    /// Module alias identifier `Foo` or `Foo.Bar` (`alias`).
    Alias = 3,
    /// Anonymous function `fn ... end` (`anonymous_function`).
    AnonymousFunction = 4,
    /// Call or stab-clause argument list (`arguments`).
    Arguments = 5,
    /// Unquoted atom literal `:ok` (`atom`).
    Atom = 6,
    /// Binary operator expression (`binary_operator`).
    BinaryOperator = 7,
    /// Bitstring literal or pattern `<<...>>` (`bitstring`).
    Bitstring = 8,
    /// Parenthesized expression or stab block `(...)` (`block`).
    Block = 9,
    /// Stab-clause right-hand body (`body`).
    Body = 10,
    /// Boolean literal `true` or `false` (`boolean`).
    Boolean = 11,
    /// Local, remote, anonymous, or chained call (`call`).
    Call = 12,
    /// `catch` clause block inside `do_block` (`catch_block`).
    CatchBlock = 13,
    /// Character codepoint literal `?a` (`char`).
    Char = 14,
    /// Single-quoted charlist or heredoc (`charlist`).
    Charlist = 15,
    /// `do ... end` block attached to a call (`do_block`).
    DoBlock = 16,
    /// Dot access, remote call target, or alias tuple `a.b` (`dot`).
    Dot = 17,
    /// `else` clause block inside `do_block` (`else_block`).
    ElseBlock = 18,
    /// Escape sequence inside a quoted literal (`escape_sequence`).
    EscapeSequence = 19,
    /// Floating-point literal (`float`).
    Float = 20,
    /// Lowercase or underscore identifier (`identifier`).
    Identifier = 21,
    /// Integer literal (`integer`).
    Integer = 22,
    /// String/sigil interpolation `#{...}` (`interpolation`).
    Interpolation = 23,
    /// Unquoted keyword key `foo:` (`keyword`).
    Keyword = 24,
    /// Keyword list container (`keywords`).
    Keywords = 25,
    /// List literal or pattern `[...]` (`list`).
    List = 26,
    /// Map or struct literal `%...{...}` (`map`).
    Map = 27,
    /// Entries container inside a map or struct (`map_content`).
    MapContent = 28,
    /// Nil literal `nil` (`nil`).
    Nil = 29,
    /// Operator used as an identifier (`operator_identifier`).
    OperatorIdentifier = 30,
    /// Single keyword `key: value` pair (`pair`).
    Pair = 31,
    /// Quoted atom literal `:"..."` (`quoted_atom`).
    QuotedAtom = 32,
    /// Literal text chunk inside a quoted literal or sigil (`quoted_content`).
    QuotedContent = 33,
    /// Quoted keyword key `"foo":` (`quoted_keyword`).
    QuotedKeyword = 34,
    /// `rescue` clause block inside `do_block` (`rescue_block`).
    RescueBlock = 35,
    /// Sigil literal `~r/.../` (`sigil`).
    Sigil = 36,
    /// Trailing sigil modifiers (`sigil_modifiers`).
    SigilModifiers = 37,
    /// Leading sigil name (`sigil_name`).
    SigilName = 38,
    /// Arrow clause `args -> body` (`stab_clause`).
    StabClause = 39,
    /// Double-quoted string or heredoc (`string`).
    String = 40,
    /// Struct module name inside `%Mod{...}` (`struct`).
    Struct = 41,
    /// Tuple literal or pattern `{...}` (`tuple`).
    Tuple = 42,
    /// Unary operator expression (`unary_operator`).
    UnaryOperator = 43,
}

impl ElixirNodeKind {
    /// Total number of concrete Elixir AST production kinds.
    pub const COUNT: usize = 44_usize;

    /// Whether `self` is guaranteed to own zero direct child AST productions.
    #[must_use = "returns whether this Elixir node kind is always a leaf"]
    #[inline]
    pub const fn is_leaf(self) -> ElixirFlag {
        if matches!(
            self,
            Self::Alias
                | Self::Atom
                | Self::Boolean
                | Self::Char
                | Self::EscapeSequence
                | Self::Float
                | Self::Identifier
                | Self::Integer
                | Self::Keyword
                | Self::Nil
                | Self::OperatorIdentifier
                | Self::QuotedContent
                | Self::SigilModifiers
                | Self::SigilName
        ) {
            ElixirFlag::Yes
        } else {
            ElixirFlag::No
        }
    }

    /// Classify whether this production kind is structurally a scalar leaf or a branch container.
    #[must_use = "returns whether this node kind is a leaf or branch production"]
    #[inline]
    pub const fn leaf_class(self) -> LeafClass {
        match self.is_leaf() {
            ElixirFlag::Yes => LeafClass::Leaf,
            ElixirFlag::No => LeafClass::Branch,
        }
    }
}

/// Compact 1-byte incoming structural field role stored inside [`FlatNode<ElixirNodeKind, ElixirField>`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirField {
    /// Edge has no named grammar field (`0`).
    None = 0,
    /// `key`: keyword pair key or access-call subscript key (`1`).
    Key = 1,
    /// `left`: left operand of a binary operator, dot, or stab clause (`2`).
    Left = 2,
    /// `operand`: operand of a unary operator (`3`).
    Operand = 3,
    /// `operator`: operator token of a binary, unary, dot, or stab production (`4`).
    Operator = 4,
    /// `quoted_end`: closing delimiter of a string, charlist, quoted atom/keyword, or sigil (`5`).
    QuotedEnd = 5,
    /// `quoted_start`: opening delimiter of a string, charlist, quoted atom/keyword, or sigil (`6`).
    QuotedStart = 6,
    /// `right`: right operand of a binary operator, dot, or stab clause (`7`).
    Right = 7,
    /// `target`: callee of a `call` or receiver of an `access_call` (`8`).
    Target = 8,
    /// `value`: value expression of a keyword `pair` (`9`).
    Value = 9,
}

impl ElixirField {
    /// Total number of Elixir structural field roles.
    pub const COUNT: usize = 10_usize;

    /// Canonical `u16` field code (`0..=9`).
    #[must_use = "returns the numeric field code for this Elixir field role"]
    #[inline]
    pub const fn code(self) -> u16 {
        match self {
            Self::None => 0_u16,
            Self::Key => 1_u16,
            Self::Left => 2_u16,
            Self::Operand => 3_u16,
            Self::Operator => 4_u16,
            Self::QuotedEnd => 5_u16,
            Self::QuotedStart => 6_u16,
            Self::Right => 7_u16,
            Self::Target => 8_u16,
            Self::Value => 9_u16,
        }
    }
}

/// Full-source UTF-8 byte range of one `# ...` line comment captured during lexing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElixirCommentSpan {
    /// Inclusive UTF-8 start byte offset (at `#`).
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset (before `\n` / `\r\n` or EOF).
    pub end: SourceOffset,
}

/// Copyable lexical summary returned in [`ryo_parser::ParsedTree::extra`] after parsing one Elixir file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElixirParseSummary {
    /// Exact bitset of Elixir lexical tokens observed while lexing this source file.
    pub tokens: ElixirTokenMask,
    /// Whether any whitespace trivia byte was skipped while lexing this source file.
    pub whitespace: ElixirWhitespacePresence,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    pub bom_len: SourceOffset,
}

const _: () = assert!(
    size_of::<ElixirNodeKind>() == 1_usize,
    "ElixirNodeKind must be 1 byte"
);
const _: () = assert!(
    size_of::<ElixirField>() == 1_usize,
    "ElixirField must be 1 byte"
);
const _: () = assert!(
    size_of::<ElixirOperator>() == 1_usize,
    "ElixirOperator must be 1 byte"
);
const _: () = assert!(
    size_of::<ElixirTokenKind>() == 1_usize,
    "ElixirTokenKind must be 1 byte"
);
const _: () = assert!(
    size_of::<FlatNode<ElixirNodeKind, ElixirField>>() == 16_usize,
    "FlatNode<ElixirNodeKind, ElixirField> must be exactly 16 bytes"
);
