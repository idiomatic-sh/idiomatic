//! RyoQL grammar reference and names of SDK validation measurements.

/// Dispatch after the public wire request has passed its schema.
pub(super) const DISPATCH: &[u8] = b"sdk.validate.dispatch";

/// RyoQL grammar productions in top-down order from `program` to lexical tokens.
pub(crate) const GRAMMAR_PRODUCTIONS: &[(&str, &str, &str)] = &[
    (
        "program",
        "line { line }, and exactly one emit_line",
        "let found = select * from \"function\"; emit found subject \"file\" key(\"span\");",
    ),
    (
        "parse_line",
        "import_line | parameter_line | step_line | observe_line | emit_line",
        "let found = select * from \"function\";",
    ),
    (
        "import_line",
        "import word from string \";\"",
        "import suppress from \"shared/suppress\";",
    ),
    (
        "fragment_program",
        "import_line | fragment_input_line | parameter_line | fragment_output_line | step_line | fragment_return_line; exactly one output and return",
        "input rows: relation<id: node>; output relation<id: node>; let result = select id from rows; return result;",
    ),
    (
        "parse_fragment_line",
        "import_line | fragment_input_line | parameter_line | fragment_output_line | step_line | fragment_return_line",
        "input rows: relation<id: node>;",
    ),
    (
        "fragment_input_line",
        "input word \":\" relation_signature \";\"",
        "input rows: relation<id: node>;",
    ),
    (
        "fragment_output_line",
        "output relation_signature \";\"",
        "output relation<id: node>;",
    ),
    (
        "relation_signature",
        "relation \"<\" word \":\" word { \",\" word \":\" word } \">\"",
        "relation<id: node, file: file>",
    ),
    (
        "fragment_return_line",
        "return word \";\"",
        "return result;",
    ),
    (
        "parameter_line",
        "param word \":\" type \";\" with type boolean, integer, string, path, glob, list<...>, set<...> or list<table>",
        "param max-lines: integer;",
    ),
    (
        "step_line",
        "let word \"=\" expression \";\"",
        "let found = select * from \"function\";",
    ),
    (
        "observe_line",
        "observe word as name_or_string \";\"",
        "observe matched as \"usage\";",
    ),
    (
        "emit_line",
        "emit word subject name_or_string key \"(\" name_or_string { \",\" name_or_string } \")\" \";\"",
        "emit found subject \"file\" key(\"span\");",
    ),
    (
        "parse_expression",
        "select | call",
        "select * from \"function\"",
    ),
    (
        "select",
        "select ( \"*\" | select_column { \",\" select_column } ) from source [ join ] [ filters ]",
        "select l.name as \"name\" from \"function\" as l join \"function\" as r on l.file = r.file where r.name != \"main\"",
    ),
    (
        "select_column",
        "( function | number | column_reference ) [ as name_or_string ]",
        "l.name as \"name\"",
    ),
    (
        "source",
        "( string | word ) [ as word ], a string naming a relation and a word a step",
        "\"function\" as l",
    ),
    (
        "join",
        "join source on join_key { and join_key }",
        " join \"function\" as r on l.file = r.file",
    ),
    (
        "join_key",
        "column_reference \"=\" column_reference",
        "l.file = r.file",
    ),
    (
        "filters",
        "where condition; after a join, alias.column names a column of that side, kept or not",
        " where name = \"main\" and line > 1",
    ),
    (
        "condition",
        "conjunction { or conjunction }, and binding tighter than or",
        "kind = \"a\" or kind = \"b\" and line > 1",
    ),
    (
        "conjunction",
        "factor { and factor }",
        "name = \"main\" and (line > 1 or line < 0)",
    ),
    (
        "factor",
        "\"(\" condition \")\" | written_membership | filter",
        "(kind = \"a\" or kind = \"b\")",
    ),
    (
        "written_membership",
        "operand [ not ] in \"[\" ( string | number ) { \",\" ( string | number ) } \"]\"",
        "kind in [\"for\", \"async-for\"]",
    ),
    (
        "filter",
        "glob_filter | float_text_filter | numeric_filter | integer_successor_filter | affix_filter | comparison_filter",
        "name = \"main\"",
    ),
    (
        "float_text_filter",
        "float_text_gte \"(\" operand \",\" operand \")\"",
        "float_text_gte(text, $limit)",
    ),
    (
        "numeric_filter",
        "numeric_gte \"(\" operand \",\" operand \")\"",
        "numeric_gte(value, 86400)",
    ),
    (
        "integer_successor_filter",
        "integer_successor \"(\" operand \",\" operand \")\"",
        "integer_successor(lower, next_lower)",
    ),
    (
        "glob_filter",
        "[ not ] glob_any \"(\" operand \",\" operand \")\"",
        "not glob_any(path, $allowed)",
    ),
    (
        "affix_filter",
        "( natural_lt | starts_with | ends_with | matches ) \"(\" operand \",\" operand \")\", a text prefix, suffix or regular-expression search",
        "ends_with(name, concat(pascal(p.pkg), \"Service\"))",
    ),
    (
        "comparison_filter",
        "operand test operand",
        "line >= $first",
    ),
    (
        "test",
        "\"=\" | \"!=\" | \"<\" | \"<=\" | \">\" | \">=\" | in | not in",
        "not in",
    ),
    (
        "operand",
        "parameter | string | number | function | column_reference",
        "$limit",
    ),
    (
        "function",
        "( concat | pascal | camel | snake | kebab | lower ) \"(\" operand { \",\" operand } \")\", each operand text: concat joins two or more; pascal, camel, snake and kebab take one, todo_lists as TodoLists, todoLists, todo_lists and todo-lists",
        "concat(pascal(p.pkg), \"Service\")",
    ),
    (
        "column_reference",
        "[ word \".\" ] name_or_string",
        "l.\"span\"",
    ),
    (
        "parse_call",
        "word \"(\" [ argument { \",\" argument } [ \",\" ] ] \")\", word being an operator",
        "project(from=found, columns=[\"path\"])",
    ),
    (
        "argument",
        "name_or_string ( \"=\" | \":\" ) value",
        "columns=[\"path\"]",
    ),
    (
        "value",
        "string | number | parameter | \"[\" [ value { \",\" value } ] \"]\" | \"{\" [ argument { \",\" argument } ] \"}\" | word",
        "{ min: 1, kinds: [\"fn\"] }",
    ),
    ("parameter", "\"$\" word", "$max-lines"),
    ("number", "digit { digit }", "400"),
    ("name_or_string", "string | word", "\"span\""),
    (
        "quoted",
        "double quote, zero or more non-quote characters, double quote",
        "\"first-name\"",
    ),
    (
        "string",
        "a double quote, any characters but a double quote, a double quote",
        "\"function\"",
    ),
    (
        "word",
        "one or more of a-z A-Z 0-9 \"_\" \"-\"",
        "max-lines",
    ),
];
