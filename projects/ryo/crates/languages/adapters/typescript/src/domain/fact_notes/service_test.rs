//! The `fact_notes` service's cases: each module a file imports by a string is noted with the place of what imports it, as the notes the
//! parse leaves of the file are read back.

use super::interface::FactNotes as _;
use super::service::FactNotesService;
use super::types::Note;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Dialect, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::projects::notes_of;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort as _;
use crate::outbound::syntax::interface::SyntaxPort as _;
use crate::outbound::syntax::types::{SyntaxSource, WalkBuffers};
use crate::oxc_parser;
use ryo_language::{ByteSlice, Count, FileId, FileTreeFactory, FileTrees as _, finished, writer};
use strum::EnumCount as _;

/// What a case starts from: a file, its path and its text: its notes, read back, each import shown as `specifier start..end`.
#[derive(Clone, Copy, Debug)]
struct Given(&'static str, &'static str);

type Input = Given;
type Value = &'static [&'static str];
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("empty_file_has_no_imports_before_encoding"),
        word: Word::Succeeds,
        input: || Given("empty.ts", ""),
        expect: Expect::Value(&[]),
    },
    Case {
        name: CaseName("each_module_imported_by_a_string_is_noted_with_its_place"),
        word: Word::Succeeds,
        input: || {
            Given(
                "item.ts",
                "import a from './a';\nexport * from \"../b\";\nexport { c } from './c.js';\nimport d = require('d');\nconst e = import('./e');\nexport const f = 1;\nimport type { G } from './g';\n",
            )
        },
        expect: Expect::Value(&[
            "./a 0..20",
            "../b 21..42",
            "./c.js 43..70",
            "d 71..95",
            "./e 106..119",
            "./g 141..170",
        ]),
    },
    Case {
        name: CaseName("a_script_block_s_imports_are_noted_at_their_place_in_the_file"),
        word: Word::Succeeds,
        input: || {
            Given(
                "item.vue",
                "<template><p>hi</p></template>\n<script lang=\"ts\">\nimport a from './a';\n</script>\n",
            )
        },
        expect: Expect::Value(&["./a 50..70"]),
    },
    Case {
        name: CaseName("a_file_with_no_import_is_noted_with_none"),
        word: Word::Succeeds,
        input: || Given("item.ts", "const x = 1;\n"),
        expect: Expect::Value(&[]),
    },
];

/// Each import of `note`, as `specifier start..end`.
fn shown(note: &Note) -> Vec<String> {
    note.imports
        .iter()
        .map(|import| {
            format!(
                "{} {}..{}",
                import.specifier.0,
                u32::from(import.start),
                u32::from(import.end)
            )
        })
        .collect()
}

/// `lines`, leaked: a case compares them with text that lives for the whole run.
fn leaked(lines: Vec<String>) -> Value {
    let lines: Vec<&'static str> = lines
        .into_iter()
        .map(|line| &*Box::leak(line.into_boxed_str()))
        .collect();
    Box::leak(lines.into_boxed_slice())
}

fn subject(Given(path, text): Input) -> Result<Value, Failure> {
    let raw = notes_of(path, text);
    let note = postcard(QuietKit).note_in(raw.as_slice()).map_err(drop)?;
    // TypeScript inputs exercise the extractor directly as well as the registered
    // codec. Vue uses the walk's embedded script extraction and offset mapping.
    if path
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("ts"))
    {
        let reader = FactNotesService::new(
            QuietKit,
            crate::fixtures::name_facts(QuietKit),
            crate::domain::syntax_reading::service::SyntaxReadingService,
        );
        let syntax = oxc_parser(
            QuietKit,
            crate::domain::fields::service::FieldsService,
            crate::numbered_fields(QuietKit),
            ryo_language::DecodedService,
            || ryo_language::TreesService,
            ryo_language::SourceTextService::owned(QuietKit),
        );
        let mut tree = FileTreeFactory::new(QuietKit).empty();
        let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
        let mut builder = writer(&mut tree, kinds);
        let mut buffers = WalkBuffers::default();
        let mut scratch =
            crate::outbound::syntax::adapters::oxc_parser::types::OxcWalkScratch::default();
        syntax
            .read(
                SyntaxSource(text.as_bytes()),
                Dialect::TypeScript,
                &mut builder,
                &mut buffers,
                &mut scratch,
            )
            .map_err(drop)?;
        let file = TypeScriptFile {
            table: finished(&mut builder),
            source: ByteSlice::from(text.as_bytes()),
            file: FileId::from(0_u32),
            model: &mut ReadIndexes::default(),
            semantics: None,
            flow: None,
            patterns: None,
            decoded: &buffers.decoded,
        };
        assert_eq!(reader.noted(&file), note);
    }
    Ok(leaked(shown(&note)))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
