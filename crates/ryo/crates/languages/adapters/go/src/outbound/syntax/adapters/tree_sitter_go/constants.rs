//! The names of the `tree_sitter_go` adapter: diagnostic text and tree-sitter-go grammar symbols.

/// What the adapter says of bytes that are not UTF-8.
pub(super) const NOT_UTF8: &str =
    "invalid UTF-8: the language reads a file as UTF-8 text, and the parser reads it no further";

/// What the adapter says of text the parser could not read.
pub(super) const UNREADABLE: &str = "syntax error: the parser could not read this text as go";

/// What the adapter says of a token the parser expected and did not find.
pub(super) const MISSING: &str = "syntax error: a token is missing here";

/// What the adapter says of a statement outside a function.
pub(super) const OUTSIDE_FUNCTION: &str =
    "syntax error: non-declaration statement outside function body";

/// What the adapter says of a list whose last element is followed by a line break and no comma.
pub(super) const NEEDS_COMMA: &str =
    "syntax error: need a trailing comma before the newline that ends the list";

/// What the adapter says of a string whose closing quote the parser did not find.
pub(super) const UNTERMINATED: &str = "syntax error: the string is not terminated";

/// The byte order mark `go/scanner` skips at the start of a file.
pub(super) const BYTE_ORDER_MARK: char = '\u{feff}';

/// The bytes `go/scanner` skips between tokens.
pub(super) const WHITE_SPACE: &[u8] = b" \t\r\n";

/// Tree-sitter Go named kind names.
pub(super) const KIND_SOURCE_FILE: &str = "source_file";
/// Tree-sitter error node kind.
pub(super) const KIND_ERROR: &str = "ERROR";
/// Tree-sitter comment node kind.
pub(super) const KIND_COMMENT: &str = "comment";
/// Tree-sitter type identifier node kind.
pub(super) const KIND_TYPE_IDENTIFIER: &str = "type_identifier";
/// Tree-sitter identifier node kind.
pub(super) const KIND_IDENTIFIER: &str = "identifier";
/// Tree-sitter field identifier node kind.
pub(super) const KIND_FIELD_IDENTIFIER: &str = "field_identifier";
/// Tree-sitter package identifier node kind.
pub(super) const KIND_PACKAGE_IDENTIFIER: &str = "package_identifier";
/// Tree-sitter label name node kind.
pub(super) const KIND_LABEL_NAME: &str = "label_name";
/// Tree-sitter blank identifier node kind.
pub(super) const KIND_BLANK_IDENTIFIER: &str = "blank_identifier";
/// Tree-sitter nil node kind.
pub(super) const KIND_NIL: &str = "nil";
/// Tree-sitter true node kind.
pub(super) const KIND_TRUE: &str = "true";
/// Tree-sitter false node kind.
pub(super) const KIND_FALSE: &str = "false";
/// Tree-sitter iota node kind.
pub(super) const KIND_IOTA: &str = "iota";
/// Tree-sitter dot node kind.
pub(super) const KIND_DOT: &str = "dot";
/// Tree-sitter integer literal node kind.
pub(super) const KIND_INT_LITERAL: &str = "int_literal";
/// Tree-sitter float literal node kind.
pub(super) const KIND_FLOAT_LITERAL: &str = "float_literal";
/// Tree-sitter imaginary literal node kind.
pub(super) const KIND_IMAGINARY_LITERAL: &str = "imaginary_literal";
/// Tree-sitter rune literal node kind.
pub(super) const KIND_RUNE_LITERAL: &str = "rune_literal";
/// Tree-sitter raw string literal node kind.
pub(super) const KIND_RAW_STRING_LITERAL: &str = "raw_string_literal";
/// Tree-sitter interpreted string literal node kind.
pub(super) const KIND_INTERPRETED_STRING_LITERAL: &str = "interpreted_string_literal";
/// Tree-sitter escape sequence node kind.
pub(super) const KIND_ESCAPE_SEQUENCE: &str = "escape_sequence";
/// Tree-sitter interpreted string content node kind.
pub(super) const KIND_INTERPRETED_STRING_CONTENT: &str = "interpreted_string_literal_content";
/// Tree-sitter raw string content node kind.
pub(super) const KIND_RAW_STRING_CONTENT: &str = "raw_string_literal_content";
/// Tree-sitter statement list node kind.
pub(super) const KIND_STATEMENT_LIST: &str = "statement_list";
/// Tree-sitter range clause node kind.
pub(super) const KIND_RANGE_CLAUSE: &str = "range_clause";
/// Tree-sitter expression list node kind.
pub(super) const KIND_EXPRESSION_LIST: &str = "expression_list";
/// Tree-sitter import spec list node kind.
pub(super) const KIND_IMPORT_SPEC_LIST: &str = "import_spec_list";
/// Tree-sitter var spec list node kind.
pub(super) const KIND_VAR_SPEC_LIST: &str = "var_spec_list";
/// Tree-sitter argument list node kind.
pub(super) const KIND_ARGUMENT_LIST: &str = "argument_list";
/// Tree-sitter variadic argument node kind.
pub(super) const KIND_VARIADIC_ARGUMENT: &str = "variadic_argument";
/// Tree-sitter literal element node kind.
pub(super) const KIND_LITERAL_ELEMENT: &str = "literal_element";
/// Tree-sitter for clause node kind.
pub(super) const KIND_FOR_CLAUSE: &str = "for_clause";
/// Tree-sitter package clause node kind.
pub(super) const KIND_PACKAGE_CLAUSE: &str = "package_clause";
/// Tree-sitter type arguments node kind.
pub(super) const KIND_TYPE_ARGUMENTS: &str = "type_arguments";
/// Tree-sitter field name list node kind.
pub(super) const KIND_FIELD_NAME_LIST: &str = "field_name_list";
/// Tree-sitter import spec node kind.
pub(super) const KIND_IMPORT_SPEC: &str = "import_spec";
/// Tree-sitter const spec node kind.
pub(super) const KIND_CONST_SPEC: &str = "const_spec";
/// Tree-sitter var spec node kind.
pub(super) const KIND_VAR_SPEC: &str = "var_spec";
/// Tree-sitter type spec node kind.
pub(super) const KIND_TYPE_SPEC: &str = "type_spec";
/// Tree-sitter type alias node kind.
pub(super) const KIND_TYPE_ALIAS: &str = "type_alias";
/// Tree-sitter parenthesized type node kind.
pub(super) const KIND_PARENTHESIZED_TYPE: &str = "parenthesized_type";
/// Tree-sitter parenthesized expression node kind.
pub(super) const KIND_PARENTHESIZED_EXPRESSION: &str = "parenthesized_expression";
/// Tree-sitter pointer type node kind.
pub(super) const KIND_POINTER_TYPE: &str = "pointer_type";
/// Tree-sitter array type node kind.
pub(super) const KIND_ARRAY_TYPE: &str = "array_type";
/// Tree-sitter slice type node kind.
pub(super) const KIND_SLICE_TYPE: &str = "slice_type";
/// Tree-sitter map type node kind.
pub(super) const KIND_MAP_TYPE: &str = "map_type";
/// Tree-sitter channel type node kind.
pub(super) const KIND_CHANNEL_TYPE: &str = "channel_type";
/// Tree-sitter negated type node kind.
pub(super) const KIND_NEGATED_TYPE: &str = "negated_type";
/// Tree-sitter qualified type node kind.
pub(super) const KIND_QUALIFIED_TYPE: &str = "qualified_type";
/// Tree-sitter selector expression node kind.
pub(super) const KIND_SELECTOR_EXPRESSION: &str = "selector_expression";
/// Tree-sitter parameter list node kind.
pub(super) const KIND_PARAMETER_LIST: &str = "parameter_list";
/// Tree-sitter type parameter list node kind.
pub(super) const KIND_TYPE_PARAMETER_LIST: &str = "type_parameter_list";
/// Tree-sitter field declaration list node kind.
pub(super) const KIND_FIELD_DECLARATION_LIST: &str = "field_declaration_list";
/// Tree-sitter parameter declaration node kind.
pub(super) const KIND_PARAMETER_DECLARATION: &str = "parameter_declaration";
/// Tree-sitter type parameter declaration node kind.
pub(super) const KIND_TYPE_PARAMETER_DECLARATION: &str = "type_parameter_declaration";
/// Tree-sitter block node kind.
pub(super) const KIND_BLOCK: &str = "block";
/// Tree-sitter expression statement node kind.
pub(super) const KIND_EXPRESSION_STATEMENT: &str = "expression_statement";
/// Tree-sitter send statement node kind.
pub(super) const KIND_SEND_STATEMENT: &str = "send_statement";
/// Tree-sitter inc statement node kind.
pub(super) const KIND_INC_STATEMENT: &str = "inc_statement";
/// Tree-sitter dec statement node kind.
pub(super) const KIND_DEC_STATEMENT: &str = "dec_statement";
/// Tree-sitter assignment statement node kind.
pub(super) const KIND_ASSIGNMENT_STATEMENT: &str = "assignment_statement";
/// Tree-sitter short var declaration node kind.
pub(super) const KIND_SHORT_VAR_DECLARATION: &str = "short_var_declaration";
/// Tree-sitter return statement node kind.
pub(super) const KIND_RETURN_STATEMENT: &str = "return_statement";
/// Tree-sitter go statement node kind.
pub(super) const KIND_GO_STATEMENT: &str = "go_statement";
/// Tree-sitter defer statement node kind.
pub(super) const KIND_DEFER_STATEMENT: &str = "defer_statement";
/// Tree-sitter if statement node kind.
pub(super) const KIND_IF_STATEMENT: &str = "if_statement";
/// Tree-sitter empty statement node kind.
pub(super) const KIND_EMPTY_STATEMENT: &str = "empty_statement";
/// Tree-sitter expression case node kind.
pub(super) const KIND_EXPRESSION_CASE: &str = "expression_case";
/// Tree-sitter default case node kind.
pub(super) const KIND_DEFAULT_CASE: &str = "default_case";
/// Tree-sitter type case node kind.
pub(super) const KIND_TYPE_CASE: &str = "type_case";
/// Tree-sitter communication case node kind.
pub(super) const KIND_COMMUNICATION_CASE: &str = "communication_case";
/// Tree-sitter binary expression node kind.
pub(super) const KIND_BINARY_EXPRESSION: &str = "binary_expression";
/// Tree-sitter index expression node kind.
pub(super) const KIND_INDEX_EXPRESSION: &str = "index_expression";
/// Tree-sitter slice expression node kind.
pub(super) const KIND_SLICE_EXPRESSION: &str = "slice_expression";
/// Tree-sitter type assertion expression node kind.
pub(super) const KIND_TYPE_ASSERTION_EXPRESSION: &str = "type_assertion_expression";
/// Tree-sitter composite literal node kind.
pub(super) const KIND_COMPOSITE_LITERAL: &str = "composite_literal";
/// Tree-sitter keyed element node kind.
pub(super) const KIND_KEYED_ELEMENT: &str = "keyed_element";
/// Tree-sitter struct type node kind.
pub(super) const KIND_STRUCT_TYPE: &str = "struct_type";
/// Tree-sitter function declaration node kind.
pub(super) const KIND_FUNCTION_DECLARATION: &str = "function_declaration";
/// Tree-sitter method declaration node kind.
pub(super) const KIND_METHOD_DECLARATION: &str = "method_declaration";
/// Tree-sitter func literal node kind.
pub(super) const KIND_FUNC_LITERAL: &str = "func_literal";
/// Tree-sitter function type node kind.
pub(super) const KIND_FUNCTION_TYPE: &str = "function_type";
/// Tree-sitter method elem node kind.
pub(super) const KIND_METHOD_ELEM: &str = "method_elem";
/// Tree-sitter type elem node kind.
pub(super) const KIND_TYPE_ELEM: &str = "type_elem";
/// Tree-sitter type constraint node kind.
pub(super) const KIND_TYPE_CONSTRAINT: &str = "type_constraint";
/// Tree-sitter generic type node kind.
pub(super) const KIND_GENERIC_TYPE: &str = "generic_type";
/// Tree-sitter type instantiation expression node kind.
pub(super) const KIND_TYPE_INSTANTIATION_EXPRESSION: &str = "type_instantiation_expression";
/// Tree-sitter call expression node kind.
pub(super) const KIND_CALL_EXPRESSION: &str = "call_expression";
/// Tree-sitter type conversion expression node kind.
pub(super) const KIND_TYPE_CONVERSION_EXPRESSION: &str = "type_conversion_expression";
/// Tree-sitter unary expression node kind.
pub(super) const KIND_UNARY_EXPRESSION: &str = "unary_expression";
/// Tree-sitter interface type node kind.
pub(super) const KIND_INTERFACE_TYPE: &str = "interface_type";
/// Tree-sitter field declaration node kind.
pub(super) const KIND_FIELD_DECLARATION: &str = "field_declaration";
/// Tree-sitter variadic parameter declaration node kind.
pub(super) const KIND_VARIADIC_PARAMETER_DECLARATION: &str = "variadic_parameter_declaration";
/// Tree-sitter implicit length array type node kind.
pub(super) const KIND_IMPLICIT_LENGTH_ARRAY_TYPE: &str = "implicit_length_array_type";
/// Tree-sitter const declaration node kind.
pub(super) const KIND_CONST_DECLARATION: &str = "const_declaration";
/// Tree-sitter var declaration node kind.
pub(super) const KIND_VAR_DECLARATION: &str = "var_declaration";
/// Tree-sitter type declaration node kind.
pub(super) const KIND_TYPE_DECLARATION: &str = "type_declaration";
/// Tree-sitter import declaration node kind.
pub(super) const KIND_IMPORT_DECLARATION: &str = "import_declaration";
/// Tree-sitter expression switch statement node kind.
pub(super) const KIND_EXPRESSION_SWITCH_STATEMENT: &str = "expression_switch_statement";
/// Tree-sitter type switch statement node kind.
pub(super) const KIND_TYPE_SWITCH_STATEMENT: &str = "type_switch_statement";
/// Tree-sitter select statement node kind.
pub(super) const KIND_SELECT_STATEMENT: &str = "select_statement";
/// Tree-sitter for statement node kind.
pub(super) const KIND_FOR_STATEMENT: &str = "for_statement";
/// Tree-sitter receive statement node kind.
pub(super) const KIND_RECEIVE_STATEMENT: &str = "receive_statement";
/// Tree-sitter literal value node kind.
pub(super) const KIND_LITERAL_VALUE: &str = "literal_value";
/// Tree-sitter break statement node kind.
pub(super) const KIND_BREAK_STATEMENT: &str = "break_statement";
/// Tree-sitter continue statement node kind.
pub(super) const KIND_CONTINUE_STATEMENT: &str = "continue_statement";
/// Tree-sitter goto statement node kind.
pub(super) const KIND_GOTO_STATEMENT: &str = "goto_statement";
/// Tree-sitter fallthrough statement node kind.
pub(super) const KIND_FALLTHROUGH_STATEMENT: &str = "fallthrough_statement";
/// Tree-sitter labeled statement node kind.
pub(super) const KIND_LABELED_STATEMENT: &str = "labeled_statement";

/// Tree-sitter field name `name`.
pub(super) const FIELD_NAME: &str = "name";
/// Tree-sitter field name `type`.
pub(super) const FIELD_TYPE: &str = "type";
/// Tree-sitter field name `result`.
pub(super) const FIELD_RESULT: &str = "result";
/// Tree-sitter field name `parameters`.
pub(super) const FIELD_PARAMETERS: &str = "parameters";
/// Tree-sitter field name `type_arguments`.
pub(super) const FIELD_TYPE_ARGUMENTS: &str = "type_arguments";
/// Tree-sitter field name `value`.
pub(super) const FIELD_VALUE: &str = "value";
/// Tree-sitter field name `alias`.
pub(super) const FIELD_ALIAS: &str = "alias";
/// Tree-sitter field name `left`.
pub(super) const FIELD_LEFT: &str = "left";

/// Token spelling `+`.
pub(super) const TOK_ADD: &str = "+";
/// Token spelling `-`.
pub(super) const TOK_SUB: &str = "-";
/// Token spelling `*`.
pub(super) const TOK_MUL: &str = "*";
/// Token spelling `/`.
pub(super) const TOK_QUO: &str = "/";
/// Token spelling `%`.
pub(super) const TOK_REM: &str = "%";
/// Token spelling `&`.
pub(super) const TOK_AND: &str = "&";
/// Token spelling `|`.
pub(super) const TOK_OR: &str = "|";
/// Token spelling `^`.
pub(super) const TOK_XOR: &str = "^";
/// Token spelling `<<`.
pub(super) const TOK_SHL: &str = "<<";
/// Token spelling `>>`.
pub(super) const TOK_SHR: &str = ">>";
/// Token spelling `&^`.
pub(super) const TOK_AND_NOT: &str = "&^";
/// Token spelling `+=`.
pub(super) const TOK_ADD_ASSIGN: &str = "+=";
/// Token spelling `-=`.
pub(super) const TOK_SUB_ASSIGN: &str = "-=";
/// Token spelling `*=`.
pub(super) const TOK_MUL_ASSIGN: &str = "*=";
/// Token spelling `/=`.
pub(super) const TOK_QUO_ASSIGN: &str = "/=";
/// Token spelling `%=`.
pub(super) const TOK_REM_ASSIGN: &str = "%=";
/// Token spelling `&=`.
pub(super) const TOK_AND_ASSIGN: &str = "&=";
/// Token spelling `|=`.
pub(super) const TOK_OR_ASSIGN: &str = "|=";
/// Token spelling `^=`.
pub(super) const TOK_XOR_ASSIGN: &str = "^=";
/// Token spelling `<<=`.
pub(super) const TOK_SHL_ASSIGN: &str = "<<=";
/// Token spelling `>>=`.
pub(super) const TOK_SHR_ASSIGN: &str = ">>=";
/// Token spelling `&^=`.
pub(super) const TOK_AND_NOT_ASSIGN: &str = "&^=";
/// Token spelling `&&`.
pub(super) const TOK_LAND: &str = "&&";
/// Token spelling `||`.
pub(super) const TOK_LOR: &str = "||";
/// Token spelling `<-`.
pub(super) const TOK_ARROW: &str = "<-";
/// Token spelling `++`.
pub(super) const TOK_INC: &str = "++";
/// Token spelling `--`.
pub(super) const TOK_DEC: &str = "--";
/// Token spelling `==`.
pub(super) const TOK_EQL: &str = "==";
/// Token spelling `<`.
pub(super) const TOK_LSS: &str = "<";
/// Token spelling `>`.
pub(super) const TOK_GTR: &str = ">";
/// Token spelling `=`.
pub(super) const TOK_ASSIGN: &str = "=";
/// Token spelling `!`.
pub(super) const TOK_NOT: &str = "!";
/// Token spelling `!=`.
pub(super) const TOK_NEQ: &str = "!=";
/// Token spelling `<=`.
pub(super) const TOK_LEQ: &str = "<=";
/// Token spelling `>=`.
pub(super) const TOK_GEQ: &str = ">=";
/// Token spelling `:=`.
pub(super) const TOK_DEFINE: &str = ":=";
/// Token spelling `...`.
pub(super) const TOK_ELLIPSIS: &str = "...";
/// Token spelling `(`.
pub(super) const TOK_LPAREN: &str = "(";
/// Token spelling `[`.
pub(super) const TOK_LBRACK: &str = "[";
/// Token spelling `{`.
pub(super) const TOK_LBRACE: &str = "{";
/// Token spelling `,`.
pub(super) const TOK_COMMA: &str = ",";
/// Token spelling `.`.
pub(super) const TOK_PERIOD: &str = ".";
/// Token spelling `)`.
pub(super) const TOK_RPAREN: &str = ")";
/// Token spelling `]`.
pub(super) const TOK_RBRACK: &str = "]";
/// Token spelling `}`.
pub(super) const TOK_RBRACE: &str = "}";
/// Token spelling `;`.
pub(super) const TOK_SEMICOLON: &str = ";";
/// Token spelling `:`.
pub(super) const TOK_COLON: &str = ":";
/// Token spelling `~`.
pub(super) const TOK_TILDE: &str = "~";
/// Token spelling `break`.
pub(super) const TOK_BREAK: &str = "break";
/// Token spelling `case`.
pub(super) const TOK_CASE: &str = "case";
/// Token spelling `chan`.
pub(super) const TOK_CHAN: &str = "chan";
/// Token spelling `const`.
pub(super) const TOK_CONST: &str = "const";
/// Token spelling `continue`.
pub(super) const TOK_CONTINUE: &str = "continue";
/// Token spelling `default`.
pub(super) const TOK_DEFAULT: &str = "default";
/// Token spelling `defer`.
pub(super) const TOK_DEFER: &str = "defer";
/// Token spelling `else`.
pub(super) const TOK_ELSE: &str = "else";
/// Token spelling `fallthrough`.
pub(super) const TOK_FALLTHROUGH: &str = "fallthrough";
/// Token spelling `for`.
pub(super) const TOK_FOR: &str = "for";
/// Token spelling `func`.
pub(super) const TOK_FUNC: &str = "func";
/// Token spelling `go`.
pub(super) const TOK_GO: &str = "go";
/// Token spelling `goto`.
pub(super) const TOK_GOTO: &str = "goto";
/// Token spelling `if`.
pub(super) const TOK_IF: &str = "if";
/// Token spelling `import`.
pub(super) const TOK_IMPORT: &str = "import";
/// Token spelling `interface`.
pub(super) const TOK_INTERFACE: &str = "interface";
/// Token spelling `map`.
pub(super) const TOK_MAP: &str = "map";
/// Token spelling `package`.
pub(super) const TOK_PACKAGE: &str = "package";
/// Token spelling `range`.
pub(super) const TOK_RANGE: &str = "range";
/// Token spelling `return`.
pub(super) const TOK_RETURN: &str = "return";
/// Token spelling `select`.
pub(super) const TOK_SELECT: &str = "select";
/// Token spelling `struct`.
pub(super) const TOK_STRUCT: &str = "struct";
/// Token spelling `switch`.
pub(super) const TOK_SWITCH: &str = "switch";
/// Token spelling `type`.
pub(super) const TOK_TYPE: &str = "type";
/// Token spelling `var`.
pub(super) const TOK_VAR: &str = "var";
