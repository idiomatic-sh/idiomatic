//! Tests for `FactNotesService`.

use super::interface::FactNotesServicePort;
use super::types::{ImportNote, ImportPath, ImportSpelling, Note};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::string_token::interface::StringTokenServicePort;
use crate::domain::string_token::types::FoundStringToken;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::notes::adapters::postcard;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_named_and_a_blank_import_both_leave_notes"),
        word: Word::Succeeds,
        input: || "package p\nimport (\n f \"fmt\"\n _ \"net/http\"\n)\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("a_decoded_newline_excludes_an_import_path"),
        word: Word::Succeeds,
        input: || "package p\nimport \"a\\nb\"\n",
        expect: Expect::Value(0),
    },
];

/// Only the complete import has a decodable path and original spelling.
fn check(service: &impl FactNotesServicePort) {
    let source = br#""f\x6dt" 0"#;
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::ImportSpec)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::BasicLit)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.token(
        syntax_types::kind_bits(Kind::Token(Token::String)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        Offset::from(8_u32),
    );
    out.leave_node(Offset::from(8_u32));
    out.leave_node(Offset::from(8_u32));
    // A recovered import may contain a literal without any string token.
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::ImportSpec)),
        FieldCode::from(0_u16),
        Offset::from(9_u32),
    );
    out.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::BasicLit)),
        FieldCode::from(0_u16),
        Offset::from(9_u32),
    );
    out.leave_node(Offset::from(10_u32));
    out.leave_node(Offset::from(10_u32));
    let built = TreeRead::finished(builder).as_ref();
    let tree = WalkedTree {
        lexical: None,
        table: built,
        source: ByteSlice::from(source.as_slice()),
        file: FileId::from(0_u32),
    };
    let expected = Note {
        imports: vec![ImportNote {
            path: ImportPath("fmt".into()),
            start: Offset::from(0_u32),
            end: Offset::from(8_u32),
            text: ImportSpelling(r#""f\x6dt""#.into()),
        }],
    };
    assert_eq!(service.noted(&tree), expected);
}

/// Model a syntax reader that cannot recover a string at the import site.
#[derive(Clone)]
struct MissingToken;

impl StringTokenServicePort for MissingToken {
    fn string_token(&self, _tree: &WalkedTree<'_>, _at: Position) -> FoundStringToken {
        FoundStringToken::Absent
    }
}

/// Read a file with the selected worker and decode the emitted bytes.
fn read_note<W>(worker: &W, source: &str) -> Note
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let bytes = crate::fixtures::manifest::notes_with(worker, "item.go", source);
    let Ok(note) = postcard::factory::new(QuietKit).note_in(ByteSlice::from(&bytes)) else {
        panic!("the encoded import note must round-trip")
    };
    note
}

/// Change only the extractor's reader and observe the decoded worker output.
fn check_reader_selection() {
    let ordinary = crate::fixtures::contracts::walk();
    let missing = crate::fixtures::contracts::selected(
        crate::domain::language::factory::new,
        |_| MissingToken,
        QuietKit,
    );
    let source = "package p\nimport \"fmt\"\nconst s = \"ignore\"\n";
    let expected = Note {
        imports: vec![ImportNote {
            path: ImportPath("fmt".into()),
            start: Offset::from(17_u32),
            end: Offset::from(22_u32),
            text: ImportSpelling("\"fmt\"".into()),
        }],
    };
    assert_eq!(read_note(&ordinary, source), expected);
    assert_eq!(read_note(&missing, source), Note::default());

    let raw = "package p\nimport . `net/http`\n";
    let dot = Note {
        imports: vec![ImportNote {
            path: ImportPath("net/http".into()),
            start: Offset::from(17_u32),
            end: Offset::from(29_u32),
            text: ImportSpelling(".`net/http`".into()),
        }],
    };
    assert_eq!(read_note(&ordinary, raw), dot);
    assert_eq!(read_note(&missing, raw), Note::default());
}

fn subject(worker: &impl WalkProviderServicePort<Instruments = QuietKit>, source: Input) -> Value {
    read_note(worker, source).imports.len()
}
#[test]
fn succeeds() {
    let worker = crate::fixtures::contracts::walk();
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&worker, source)));
    check(&super::factory::new(
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::literals::factory::new(QuietKit),
        QuietKit,
    ));
    check_reader_selection();
}
