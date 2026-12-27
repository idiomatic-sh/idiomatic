//! Compact 1-byte Go 1.24 AST node, field, flag, comment, and parse-summary schemas.

use crate::tokens::{GoOperator, GoTokenKind, GoTokenMask};
use ryo_parser::{FlatNode, SourceOffset, SourceSpan};

/// Closed 1-byte binary flag avoiding bare `bool` in production parser APIs and internals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GoFlag {
    /// Condition is absent or false.
    No,
    /// Condition is present or true.
    Yes,
}

/// Whether any ASCII whitespace byte was observed while lexing a Go source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GoWhitespacePresence {
    /// No ASCII whitespace bytes appeared in the source text.
    Absent,
    /// At least one ASCII whitespace byte appeared in the source text.
    Present,
}

/// Compact 1-byte Go 1.24 AST production kind (`106` variants, matching `tree-sitter-go 0.25.0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GoNodeKind {
    /// `argument_list`.
    ArgumentList = 0,
    /// `array_type`.
    ArrayType = 1,
    /// `assignment_statement`.
    AssignmentStatement = 2,
    /// `binary_expression`.
    BinaryExpression = 3,
    /// `blank_identifier`.
    BlankIdentifier = 4,
    /// `block`.
    Block = 5,
    /// `break_statement`.
    BreakStatement = 6,
    /// `call_expression`.
    CallExpression = 7,
    /// `channel_type`.
    ChannelType = 8,
    /// `communication_case`.
    CommunicationCase = 9,
    /// `composite_literal`.
    CompositeLiteral = 10,
    /// `const_declaration`.
    ConstDeclaration = 11,
    /// `const_spec`.
    ConstSpec = 12,
    /// `continue_statement`.
    ContinueStatement = 13,
    /// `dec_statement`.
    DecStatement = 14,
    /// `default_case`.
    DefaultCase = 15,
    /// `defer_statement`.
    DeferStatement = 16,
    /// `dot`.
    Dot = 17,
    /// `empty_statement`.
    EmptyStatement = 18,
    /// `escape_sequence`.
    EscapeSequence = 19,
    /// `expression_case`.
    ExpressionCase = 20,
    /// `expression_list`.
    ExpressionList = 21,
    /// `expression_statement`.
    ExpressionStatement = 22,
    /// `expression_switch_statement`.
    ExpressionSwitchStatement = 23,
    /// `fallthrough_statement`.
    FallthroughStatement = 24,
    /// `false`.
    False = 25,
    /// `field_declaration`.
    FieldDeclaration = 26,
    /// `field_declaration_list`.
    FieldDeclarationList = 27,
    /// `field_identifier`.
    FieldIdentifier = 28,
    /// `float_literal`.
    FloatLiteral = 29,
    /// `for_clause`.
    ForClause = 30,
    /// `for_statement`.
    ForStatement = 31,
    /// `func_literal`.
    FuncLiteral = 32,
    /// `function_declaration`.
    FunctionDeclaration = 33,
    /// `function_type`.
    FunctionType = 34,
    /// `generic_type`.
    GenericType = 35,
    /// `go_statement`.
    GoStatement = 36,
    /// `goto_statement`.
    GotoStatement = 37,
    /// `identifier`.
    Identifier = 38,
    /// `if_statement`.
    IfStatement = 39,
    /// `imaginary_literal`.
    ImaginaryLiteral = 40,
    /// `implicit_length_array_type`.
    ImplicitLengthArrayType = 41,
    /// `import_declaration`.
    ImportDeclaration = 42,
    /// `import_spec`.
    ImportSpec = 43,
    /// `import_spec_list`.
    ImportSpecList = 44,
    /// `inc_statement`.
    IncStatement = 45,
    /// `index_expression`.
    IndexExpression = 46,
    /// `int_literal`.
    IntLiteral = 47,
    /// `interface_type`.
    InterfaceType = 48,
    /// `interpreted_string_literal`.
    InterpretedStringLiteral = 49,
    /// `interpreted_string_literal_content`.
    InterpretedStringLiteralContent = 50,
    /// `iota`.
    Iota = 51,
    /// `keyed_element`.
    KeyedElement = 52,
    /// `label_name`.
    LabelName = 53,
    /// `labeled_statement`.
    LabeledStatement = 54,
    /// `literal_element`.
    LiteralElement = 55,
    /// `literal_value`.
    LiteralValue = 56,
    /// `map_type`.
    MapType = 57,
    /// `method_declaration`.
    MethodDeclaration = 58,
    /// `method_elem`.
    MethodElem = 59,
    /// `negated_type`.
    NegatedType = 60,
    /// `nil`.
    Nil = 61,
    /// `package_clause`.
    PackageClause = 62,
    /// `package_identifier`.
    PackageIdentifier = 63,
    /// `parameter_declaration`.
    ParameterDeclaration = 64,
    /// `parameter_list`.
    ParameterList = 65,
    /// `parenthesized_expression`.
    ParenthesizedExpression = 66,
    /// `parenthesized_type`.
    ParenthesizedType = 67,
    /// `pointer_type`.
    PointerType = 68,
    /// `qualified_type`.
    QualifiedType = 69,
    /// `range_clause`.
    RangeClause = 70,
    /// `raw_string_literal`.
    RawStringLiteral = 71,
    /// `raw_string_literal_content`.
    RawStringLiteralContent = 72,
    /// `receive_statement`.
    ReceiveStatement = 73,
    /// `return_statement`.
    ReturnStatement = 74,
    /// `rune_literal`.
    RuneLiteral = 75,
    /// `select_statement`.
    SelectStatement = 76,
    /// `selector_expression`.
    SelectorExpression = 77,
    /// `send_statement`.
    SendStatement = 78,
    /// `short_var_declaration`.
    ShortVarDeclaration = 79,
    /// `slice_expression`.
    SliceExpression = 80,
    /// `slice_type`.
    SliceType = 81,
    /// `source_file`.
    SourceFile = 82,
    /// `statement_list`.
    StatementList = 83,
    /// `struct_type`.
    StructType = 84,
    /// `true`.
    True = 85,
    /// `type_alias`.
    TypeAlias = 86,
    /// `type_arguments`.
    TypeArguments = 87,
    /// `type_assertion_expression`.
    TypeAssertionExpression = 88,
    /// `type_case`.
    TypeCase = 89,
    /// `type_constraint`.
    TypeConstraint = 90,
    /// `type_conversion_expression`.
    TypeConversionExpression = 91,
    /// `type_declaration`.
    TypeDeclaration = 92,
    /// `type_elem`.
    TypeElem = 93,
    /// `type_identifier`.
    TypeIdentifier = 94,
    /// `type_instantiation_expression`.
    TypeInstantiationExpression = 95,
    /// `type_parameter_declaration`.
    TypeParameterDeclaration = 96,
    /// `type_parameter_list`.
    TypeParameterList = 97,
    /// `type_spec`.
    TypeSpec = 98,
    /// `type_switch_statement`.
    TypeSwitchStatement = 99,
    /// `unary_expression`.
    UnaryExpression = 100,
    /// `var_declaration`.
    VarDeclaration = 101,
    /// `var_spec`.
    VarSpec = 102,
    /// `var_spec_list`.
    VarSpecList = 103,
    /// `variadic_argument`.
    VariadicArgument = 104,
    /// `variadic_parameter_declaration`.
    VariadicParameterDeclaration = 105,
}

impl GoNodeKind {
    /// Total number of Go AST production kinds.
    pub const COUNT: usize = 106_usize;

    /// Whether `self` is guaranteed to own zero direct named child productions.
    #[must_use = "returns whether this Go node kind is always a leaf"]
    #[inline]
    pub const fn is_leaf(self) -> GoFlag {
        if matches!(
            self,
            Self::BlankIdentifier
                | Self::Dot
                | Self::EmptyStatement
                | Self::EscapeSequence
                | Self::FallthroughStatement
                | Self::False
                | Self::FieldIdentifier
                | Self::FloatLiteral
                | Self::Identifier
                | Self::ImaginaryLiteral
                | Self::IntLiteral
                | Self::InterpretedStringLiteralContent
                | Self::Iota
                | Self::LabelName
                | Self::Nil
                | Self::PackageIdentifier
                | Self::RawStringLiteralContent
                | Self::RuneLiteral
                | Self::True
                | Self::TypeIdentifier
        ) {
            GoFlag::Yes
        } else {
            GoFlag::No
        }
    }
}

/// Compact 1-byte incoming structural field role for a Go AST child edge (`36` variants).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GoField {
    /// Unfielded child edge (`0`).
    None = 0,
    /// `alias`.
    Alias = 1,
    /// `alternative`.
    Alternative = 2,
    /// `arguments`.
    Arguments = 3,
    /// `body`.
    Body = 4,
    /// `capacity`.
    Capacity = 5,
    /// `channel`.
    Channel = 6,
    /// `communication`.
    Communication = 7,
    /// `condition`.
    Condition = 8,
    /// `consequence`.
    Consequence = 9,
    /// `element`.
    Element = 10,
    /// `end`.
    End = 11,
    /// `field`.
    Field = 12,
    /// `function`.
    Function = 13,
    /// `index`.
    Index = 14,
    /// `initializer`.
    Initializer = 15,
    /// `key`.
    Key = 16,
    /// `label`.
    Label = 17,
    /// `left`.
    Left = 18,
    /// `length`.
    Length = 19,
    /// `name`.
    Name = 20,
    /// `operand`.
    Operand = 21,
    /// `operator`.
    Operator = 22,
    /// `package`.
    Package = 23,
    /// `parameters`.
    Parameters = 24,
    /// `path`.
    Path = 25,
    /// `receiver`.
    Receiver = 26,
    /// `result`.
    Result = 27,
    /// `right`.
    Right = 28,
    /// `start`.
    Start = 29,
    /// `tag`.
    Tag = 30,
    /// `type`.
    Type = 31,
    /// `type_arguments`.
    TypeArguments = 32,
    /// `type_parameters`.
    TypeParameters = 33,
    /// `update`.
    Update = 34,
    /// `value`.
    Value = 35,
}

impl GoField {
    /// Total number of Go structural field roles.
    pub const COUNT: usize = 36_usize;
}

/// One Go line (`//...`) or block (`/*...*/`) comment span captured by the SWAR scanner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GoCommentSpan {
    /// Full comment span including delimiters (`//` or `/*`..`*/`).
    pub span: SourceSpan,
    /// Inner comment body span excluding delimiters and trailing `\r` on line comments.
    pub body: SourceSpan,
}

/// Copyable lexical summary returned in `ParsedTree::extra` after parsing one Go source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoParseSummary {
    /// Exact bitset of Go lexical tokens observed while lexing this source file.
    pub tokens: GoTokenMask,
    /// Whether any ASCII whitespace byte appeared in this source file.
    pub whitespace: GoWhitespacePresence,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    pub bom_len: SourceOffset,
}

const _: () = assert!(
    size_of::<GoNodeKind>() == 1_usize,
    "GoNodeKind must be 1 byte"
);
const _: () = assert!(size_of::<GoField>() == 1_usize, "GoField must be 1 byte");
const _: () = assert!(
    size_of::<GoTokenKind>() == 1_usize,
    "GoTokenKind must be 1 byte"
);
const _: () = assert!(
    size_of::<GoOperator>() == 1_usize,
    "GoOperator must be 1 byte"
);
const _: () = assert!(
    size_of::<FlatNode<GoNodeKind, GoField>>() == 16_usize,
    "FlatNode<GoNodeKind, GoField> must be exactly 16 bytes"
);
