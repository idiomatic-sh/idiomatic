//! Source admission, catalog identity and borrowed values used by independent consumers.
use crate::cases_test as cases;
use crate::cases_test::ROOT;
use crate::program::types::FragmentProgram;
use crate::program::types::WrittenProgram;
use crate::program_text::interface::ProgramTextServicePort;
use crate::query_tokens::types::QueryText;
use crate::query_tokens::types::QueryView;
use crate::ryo_ql_syntax::errors::QueryBundleError;
use crate::ryo_ql_syntax::errors::SyntaxError;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use crate::ryo_ql_syntax::schema::CatalogSources;
use crate::ryo_ql_syntax::schema::QueryBundle;
use crate::ryo_ql_syntax::schema::QueryModuleCatalog;
use crate::ryo_ql_syntax::schema::QueryModuleSource;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use crate::ryo_ql_syntax::types::QueryModuleText;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::collections::BTreeMap;

#[test]
fn blank_inputs_and_root_collisions_keep_their_original_refusals() {
    let catalog =
        QueryModuleCatalog::try_from(Vec::from([QueryModuleSource::try_from(QueryModuleText {
            id: "taken".into(),
            text: "input".into(),
        })
        .expect("valid module")]))
        .expect("one module");
    let cases = [
        (
            RyoQlQuery::try_from(QueryView::from(" \n")).expect_err("blank borrowed source"),
            (QueryBundleError::BlankQuery, "a query is not blank"),
        ),
        (
            RyoQlQuery::try_from(QueryText::from(String::new())).expect_err("blank owned source"),
            (QueryBundleError::BlankQuery, "a query is not blank"),
        ),
        (
            RyoQlQuery::try_from(QueryBundle {
                id: "".into(),
                text: "".into(),
                catalog: &catalog,
            })
            .expect_err("blank root bytes take priority"),
            (QueryBundleError::BlankRootText, "root query text is blank"),
        ),
        (
            RyoQlQuery::try_from(QueryBundle {
                id: " ".into(),
                text: "root".into(),
                catalog: &catalog,
            })
            .expect_err("blank root id"),
            (QueryBundleError::BlankSourceId, "query source id is blank"),
        ),
    ];
    for (error, (variant, expected)) in cases {
        match variant {
            QueryBundleError::BlankQuery => assert!(matches!(error, QueryBundleError::BlankQuery)),
            QueryBundleError::BlankRootText => {
                assert!(matches!(error, QueryBundleError::BlankRootText));
            }
            QueryBundleError::BlankSourceId => {
                assert!(matches!(error, QueryBundleError::BlankSourceId));
            }
            QueryBundleError::DuplicateSourceId { .. } => panic!("distinct source cases"),
        }
        assert_eq!(error.to_string(), expected);
    }
    assert_eq!(
        RyoQlQuery::try_from(QueryBundle {
            id: "taken".into(),
            text: "root".into(),
            catalog: &catalog
        })
        .expect_err("collides with module")
        .to_string(),
        "query source id `taken` is duplicated"
    );
}

/// One production of the grammar as this adapter reads it: the parser fn that reads it, how it is written, and text it reads whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GrammarLine {
    /// The parser fn that reads it.
    pub name: &'static str,
    /// How it is written: quoted text is written as is, a bare lowercase word is a keyword or another production.
    pub form: &'static str,
    /// Text the parser fn reads to its end.
    pub example: &'static str,
}

/// The grammar of RyoQL, one line for each parser fn of the adapter, from the whole program down to a word.
pub(crate) const GRAMMAR: &[GrammarLine] = &[
    GrammarLine {
        name: "program",
        form: "line { line }, and exactly one emit_line",
        example: "let found = select * from \"function\"; emit found subject \"file\" key(\"span\");",
    },
    GrammarLine {
        name: "parse_line",
        form: "import_line | parameter_line | step_line | observe_line | emit_line",
        example: "let found = select * from \"function\";",
    },
    GrammarLine {
        name: "import_line",
        form: "import word from string \";\"",
        example: "import suppress from \"shared/suppress\";",
    },
    GrammarLine {
        name: "fragment_program",
        form: "import_line | fragment_input_line | parameter_line | fragment_output_line | step_line | fragment_return_line; exactly one output and return",
        example: "input rows: relation<id: node>; output relation<id: node>; let result = select id from rows; return result;",
    },
    GrammarLine {
        name: "parse_fragment_line",
        form: "import_line | fragment_input_line | parameter_line | fragment_output_line | step_line | fragment_return_line",
        example: "input rows: relation<id: node>;",
    },
    GrammarLine {
        name: "fragment_input_line",
        form: "input word \":\" relation_signature \";\"",
        example: "input rows: relation<id: node>;",
    },
    GrammarLine {
        name: "fragment_output_line",
        form: "output relation_signature \";\"",
        example: "output relation<id: node>;",
    },
    GrammarLine {
        name: "relation_signature",
        form: "relation \"<\" word \":\" word { \",\" word \":\" word } \">\"",
        example: "relation<id: node, file: file>",
    },
    GrammarLine {
        name: "fragment_return_line",
        form: "return word \";\"",
        example: "return result;",
    },
    GrammarLine {
        name: "parameter_line",
        form: "param word \":\" type \";\" with type boolean, integer, string, path, glob, list<...>, set<...> or list<table>",
        example: "param max-lines: integer;",
    },
    GrammarLine {
        name: "step_line",
        form: "let word \"=\" expression \";\"",
        example: "let found = select * from \"function\";",
    },
    GrammarLine {
        name: "observe_line",
        form: "observe word as name_or_string \";\"",
        example: "observe matched as \"usage\";",
    },
    GrammarLine {
        name: "emit_line",
        form: "emit word subject name_or_string key \"(\" name_or_string { \",\" name_or_string } \")\" \";\"",
        example: "emit found subject \"file\" key(\"span\");",
    },
    GrammarLine {
        name: "parse_expression",
        form: "select | call",
        example: "select * from \"function\"",
    },
    GrammarLine {
        name: "select",
        form: "select ( \"*\" | select_column { \",\" select_column } ) from source [ join ] [ filters ]",
        example: "select l.name as \"name\" from \"function\" as l join \"function\" as r on l.file = r.file where r.name != \"main\"",
    },
    GrammarLine {
        name: "select_column",
        form: "( function | number | column_reference ) [ as name_or_string ]",
        example: "l.name as \"name\"",
    },
    GrammarLine {
        name: "source",
        form: "( string | word ) [ as word ], a string naming a relation and a word a step",
        example: "\"function\" as l",
    },
    GrammarLine {
        name: "join",
        form: "join source on join_key { and join_key }",
        example: " join \"function\" as r on l.file = r.file",
    },
    GrammarLine {
        name: "join_key",
        form: "column_reference \"=\" column_reference",
        example: "l.file = r.file",
    },
    GrammarLine {
        name: "filters",
        form: "where condition; after a join, alias.column names a column of that side, kept or not",
        example: " where name = \"main\" and line > 1",
    },
    GrammarLine {
        name: "condition",
        form: "conjunction { or conjunction }, and binding tighter than or",
        example: "kind = \"a\" or kind = \"b\" and line > 1",
    },
    GrammarLine {
        name: "conjunction",
        form: "factor { and factor }",
        example: "name = \"main\" and (line > 1 or line < 0)",
    },
    GrammarLine {
        name: "factor",
        form: "\"(\" condition \")\" | written_membership | filter",
        example: "(kind = \"a\" or kind = \"b\")",
    },
    GrammarLine {
        name: "written_membership",
        form: "operand [ not ] in \"[\" ( string | number ) { \",\" ( string | number ) } \"]\"",
        example: "kind in [\"for\", \"async-for\"]",
    },
    GrammarLine {
        name: "filter",
        form: "glob_filter | float_text_filter | numeric_filter | integer_successor_filter | affix_filter | comparison_filter",
        example: "name = \"main\"",
    },
    GrammarLine {
        name: "float_text_filter",
        form: "float_text_gte \"(\" operand \",\" operand \")\"",
        example: "float_text_gte(text, $limit)",
    },
    GrammarLine {
        name: "numeric_filter",
        form: "numeric_gte \"(\" operand \",\" operand \")\"",
        example: "numeric_gte(value, 86400)",
    },
    GrammarLine {
        name: "integer_successor_filter",
        form: "integer_successor \"(\" operand \",\" operand \")\"",
        example: "integer_successor(lower, next_lower)",
    },
    GrammarLine {
        name: "glob_filter",
        form: "[ not ] glob_any \"(\" operand \",\" operand \")\"",
        example: "not glob_any(path, $allowed)",
    },
    GrammarLine {
        name: "affix_filter",
        form: "( natural_lt | starts_with | ends_with | matches ) \"(\" operand \",\" operand \")\", a text prefix, suffix or regular-expression search",
        example: "ends_with(name, concat(pascal(p.pkg), \"Service\"))",
    },
    GrammarLine {
        name: "comparison_filter",
        form: "operand test operand",
        example: "line >= $first",
    },
    GrammarLine {
        name: "test",
        form: "\"=\" | \"!=\" | \"<\" | \"<=\" | \">\" | \">=\" | in | not in",
        example: "not in",
    },
    GrammarLine {
        name: "operand",
        form: "parameter | string | number | function | column_reference",
        example: "$limit",
    },
    GrammarLine {
        name: "function",
        form: "( concat | pascal | camel | snake | kebab | lower ) \"(\" operand { \",\" operand } \")\", each operand text: concat joins two or more; pascal, camel, snake and kebab take one, todo_lists as TodoLists, todoLists, todo_lists and todo-lists",
        example: "concat(pascal(p.pkg), \"Service\")",
    },
    GrammarLine {
        name: "column_reference",
        form: "[ word \".\" ] name_or_string",
        example: "l.\"span\"",
    },
    GrammarLine {
        name: "parse_call",
        form: "word \"(\" [ argument { \",\" argument } [ \",\" ] ] \")\", word being an operator",
        example: "project(from=found, columns=[\"path\"])",
    },
    GrammarLine {
        name: "argument",
        form: "name_or_string ( \"=\" | \":\" ) value",
        example: "columns=[\"path\"]",
    },
    GrammarLine {
        name: "value",
        form: "string | number | parameter | \"[\" [ value { \",\" value } ] \"]\" | \"{\" [ argument { \",\" argument } ] \"}\" | word",
        example: "{ min: 1, kinds: [\"fn\"] }",
    },
    GrammarLine {
        name: "parameter",
        form: "\"$\" word",
        example: "$max-lines",
    },
    GrammarLine {
        name: "number",
        form: "digit { digit }",
        example: "400",
    },
    GrammarLine {
        name: "name_or_string",
        form: "string | word",
        example: "\"span\"",
    },
    // The borrowed lexical primitive introduced to avoid allocating a temporary column spelling.
    GrammarLine {
        name: "quoted",
        form: "double quote, zero or more non-quote characters, double quote",
        example: "\"first-name\"",
    },
    GrammarLine {
        name: "string",
        form: "a double quote, any characters but a double quote, a double quote",
        example: "\"function\"",
    },
    GrammarLine {
        name: "word",
        form: "one or more of a-z A-Z 0-9 \"_\" \"-\"",
        example: "max-lines",
    },
];

#[test]
fn read_records_one_entry_for_each_complete_root_and_refusal() {
    let kit = Recorder::default();
    let reader = crate::ryo_ql_syntax::factory::new(cases::grammar(kit.clone()), kit.clone());
    let program = reader.read(ROOT.into()).expect("valid root");
    assert_eq!(program.steps.len(), 1);
    assert_eq!(program.emit.step.0.to_string(), "hits");
    assert!(matches!(
        reader.read("broken".into()),
        Err(SyntaxError::Unreadable { .. })
    ));
    let snapshot = kit.snapshot().expect("balanced root reads");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.syntax.read"].calls, 2);
}

#[test]
fn truncated_step_preserves_the_captured_refusal_and_offset() {
    let reader = crate::ryo_ql_syntax::factory::new(cases::grammar(Off), Off);
    let refusal = reader
        .read("let nope = ;".into())
        .expect_err("missing right-hand side");
    assert_eq!(
        refusal.to_string(),
        "expected an `import`, `param`, `let`, `observe` or `emit` line at byte 0"
    );
}

struct Grammar(WrittenProgram, FragmentProgram);

impl ProgramTextServicePort for Grammar {
    fn read_program(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        assert_eq!(<&str>::from(text), "root placeholder");
        Ok(self.0.clone())
    }
    fn read_module(&self, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError> {
        assert_eq!(<&str>::from(text), "module placeholder");
        Ok(self.1.clone())
    }
}
#[test]
fn bundle_uses_the_selected_grammar_for_root_and_fragment() {
    let kit = Recorder::default();
    let root = cases::parser().read(ROOT.into()).expect("fixture root");
    let request = cases::request(
        "root placeholder",
        &cases::catalog(&[("chosen", "module placeholder")]),
    );
    let id = CatalogSources::from(<&QueryModuleCatalog>::from(&request.text))
        .next()
        .expect("named document")
        .id;
    let module = cases::parser()
        .read_fragment(id, cases::FRAGMENT.into())
        .expect("fixture fragment");
    let parser =
        crate::ryo_ql_syntax::factory::new(Grammar(root.clone(), module.clone()), kit.clone());
    let actual = parser.read_bundle(&request.text).expect("selected grammar");
    assert_eq!(actual.root, root);
    assert_eq!(actual.fragments, BTreeMap::from([(id.clone(), module)]));
    let recording = kit.snapshot().expect("replacement balances syntax clocks");
    let points = &recording.threads[&std::thread::current().id()].points;
    for point in [
        "ryoql.syntax.bundle",
        "ryoql.syntax.root",
        "ryoql.syntax.read",
        "ryoql.syntax.fragment",
    ] {
        assert_eq!(points[point].calls, 1, "{point}");
    }
}

fn check(service: &impl RyoQlSyntaxServicePort) {
    assert_eq!(
        service
            .read(ROOT.into())
            .expect("root")
            .emit
            .step
            .0
            .as_ref(),
        "hits"
    );
    assert!(matches!(
        service.read("broken".into()),
        Err(SyntaxError::Unreadable { .. })
    ));
}
#[test]
fn selected_service_contract() {
    check(&cases::parser());
}
