//! Closed Go AST production vocabulary matching `tree-sitter-go 0.25.0` in kebab-case.

/// Named concrete AST productions of `tree-sitter-go` (excluding `comment`, which is a trivia token).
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
    /// `argument_list`.
    ArgumentList,
    /// `array_type`.
    ArrayType,
    /// `assignment_statement`.
    AssignmentStatement,
    /// `binary_expression`.
    BinaryExpression,
    /// `blank_identifier`.
    BlankIdentifier,
    /// `block`.
    Block,
    /// `break_statement`.
    BreakStatement,
    /// `call_expression`.
    CallExpression,
    /// `channel_type`.
    ChannelType,
    /// `communication_case`.
    CommunicationCase,
    /// `composite_literal`.
    CompositeLiteral,
    /// `const_declaration`.
    ConstDeclaration,
    /// `const_spec`.
    ConstSpec,
    /// `continue_statement`.
    ContinueStatement,
    /// `dec_statement`.
    DecStatement,
    /// `default_case`.
    DefaultCase,
    /// `defer_statement`.
    DeferStatement,
    /// `dot`.
    Dot,
    /// `empty_statement`.
    EmptyStatement,
    /// `escape_sequence`.
    EscapeSequence,
    /// `expression_case`.
    ExpressionCase,
    /// `expression_list`.
    ExpressionList,
    /// `expression_statement`.
    ExpressionStatement,
    /// `expression_switch_statement`.
    ExpressionSwitchStatement,
    /// `fallthrough_statement`.
    FallthroughStatement,
    /// `false`.
    False,
    /// `field_declaration`.
    FieldDeclaration,
    /// `field_declaration_list`.
    FieldDeclarationList,
    /// `field_identifier`.
    FieldIdentifier,
    /// `float_literal`.
    FloatLiteral,
    /// `for_clause`.
    ForClause,
    /// `for_statement`.
    ForStatement,
    /// `func_literal`.
    FuncLiteral,
    /// `function_declaration`.
    FunctionDeclaration,
    /// `function_type`.
    FunctionType,
    /// `generic_type`.
    GenericType,
    /// `go_statement`.
    GoStatement,
    /// `goto_statement`.
    GotoStatement,
    /// `identifier`.
    Identifier,
    /// `if_statement`.
    IfStatement,
    /// `imaginary_literal`.
    ImaginaryLiteral,
    /// `implicit_length_array_type`.
    ImplicitLengthArrayType,
    /// `import_declaration`.
    ImportDeclaration,
    /// `import_spec`.
    ImportSpec,
    /// `import_spec_list`.
    ImportSpecList,
    /// `inc_statement`.
    IncStatement,
    /// `index_expression`.
    IndexExpression,
    /// `int_literal`.
    IntLiteral,
    /// `interface_type`.
    InterfaceType,
    /// `interpreted_string_literal`.
    InterpretedStringLiteral,
    /// `interpreted_string_literal_content`.
    InterpretedStringLiteralContent,
    /// `iota`.
    Iota,
    /// `keyed_element`.
    KeyedElement,
    /// `label_name`.
    LabelName,
    /// `labeled_statement`.
    LabeledStatement,
    /// `literal_element`.
    LiteralElement,
    /// `literal_value`.
    LiteralValue,
    /// `map_type`.
    MapType,
    /// `method_declaration`.
    MethodDeclaration,
    /// `method_elem`.
    MethodElem,
    /// `negated_type`.
    NegatedType,
    /// `nil`.
    Nil,
    /// `package_clause`.
    PackageClause,
    /// `package_identifier`.
    PackageIdentifier,
    /// `parameter_declaration`.
    ParameterDeclaration,
    /// `parameter_list`.
    ParameterList,
    /// `parenthesized_expression`.
    ParenthesizedExpression,
    /// `parenthesized_type`.
    ParenthesizedType,
    /// `pointer_type`.
    PointerType,
    /// `qualified_type`.
    QualifiedType,
    /// `range_clause`.
    RangeClause,
    /// `raw_string_literal`.
    RawStringLiteral,
    /// `raw_string_literal_content`.
    RawStringLiteralContent,
    /// `receive_statement`.
    ReceiveStatement,
    /// `return_statement`.
    ReturnStatement,
    /// `rune_literal`.
    RuneLiteral,
    /// `select_statement`.
    SelectStatement,
    /// `selector_expression`.
    SelectorExpression,
    /// `send_statement`.
    SendStatement,
    /// `short_var_declaration`.
    ShortVarDeclaration,
    /// `slice_expression`.
    SliceExpression,
    /// `slice_type`.
    SliceType,
    /// `source_file`.
    SourceFile,
    /// `statement_list`.
    StatementList,
    /// `struct_type`.
    StructType,
    /// `true`.
    True,
    /// `type_alias`.
    TypeAlias,
    /// `type_arguments`.
    TypeArguments,
    /// `type_assertion_expression`.
    TypeAssertionExpression,
    /// `type_case`.
    TypeCase,
    /// `type_constraint`.
    TypeConstraint,
    /// `type_conversion_expression`.
    TypeConversionExpression,
    /// `type_declaration`.
    TypeDeclaration,
    /// `type_elem`.
    TypeElem,
    /// `type_identifier`.
    TypeIdentifier,
    /// `type_instantiation_expression`.
    TypeInstantiationExpression,
    /// `type_parameter_declaration`.
    TypeParameterDeclaration,
    /// `type_parameter_list`.
    TypeParameterList,
    /// `type_spec`.
    TypeSpec,
    /// `type_switch_statement`.
    TypeSwitchStatement,
    /// `unary_expression`.
    UnaryExpression,
    /// `var_declaration`.
    VarDeclaration,
    /// `var_spec`.
    VarSpec,
    /// `var_spec_list`.
    VarSpecList,
    /// `variadic_argument`.
    VariadicArgument,
    /// `variadic_parameter_declaration`.
    VariadicParameterDeclaration,
}
