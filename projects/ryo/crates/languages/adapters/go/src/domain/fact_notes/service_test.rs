//! Tests for `FactNotesService`.

use super::interface::FactNotesServicePort;
use super::types::{ImportNote, ImportPath, ImportSpelling, Note};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::go_names::interface::StringTokenServicePort;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort as _;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, Count, FileId, Instruments, Offset, Position, WalkFactoryServicePort as _, finished,
    writer,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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

/// Check both decoded import paths and the original escaped spellings.
fn check(service: &impl FactNotesServicePort) {
    let source = br#""f\x6dt""#;
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    out.enter(Kind::Node(Node::ImportSpec), Offset::from(0_u32));
    out.enter(Kind::Node(Node::BasicLit), Offset::from(0_u32));
    out.token(
        Kind::Token(Token::String),
        Offset::from(0_u32),
        Offset::from(8_u32),
        None,
    );
    out.leave(Offset::from(8_u32));
    out.leave(Offset::from(8_u32));
    let built = finished(&mut builder);
    let tree = WalkedTree {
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

/// Record the token requests made by the selected worker.
struct TracedNames {
    /// The test caller observes the same count.
    calls: Arc<AtomicUsize>,
    /// Preserve the production reader's answers.
    names: GoNamesService,
}

impl StringTokenServicePort for TracedNames {
    fn string_token(
        &self,
        tree: &WalkedTree<'_, impl Instruments>,
        at: Position,
    ) -> Option<Position> {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.names.string_token(tree, at)
    }
}

/// Read a file with the selected worker and decode the emitted bytes.
fn read_note<W>(worker: &W, source: &str) -> Note
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let bytes = crate::fixtures::projects::notes_with(worker, "item.go", source);
    let Ok(note) = postcard(QuietKit).note_in(bytes.as_slice()) else {
        panic!("the encoded import note must round-trip")
    };
    note
}

/// Both workers must read the same specifier and skip the ordinary string.
fn check_reader_selection() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let traced =
        crate::factory::build_walk(QuietKit, crate::domain::language::factory::new, move || {
            TracedNames {
                names: GoNamesService,
                calls: Arc::clone(&observed),
            }
        });
    let source = "package p\nimport \"fmt\"\nconst s = \"ignore\"\n";
    let expected = Note {
        imports: vec![ImportNote {
            path: ImportPath("fmt".into()),
            start: Offset::from(17_u32),
            end: Offset::from(22_u32),
            text: ImportSpelling("\"fmt\"".into()),
        }],
    };
    assert_eq!(
        read_note(&crate::fixtures::contracts::walk(), source),
        expected
    );
    assert_eq!(read_note(&traced.worker(), source), expected);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[test]
fn succeeds() {
    let worker = crate::fixtures::contracts::walk();
    run(CASES, Word::Succeeds, |source| {
        Ok(read_note(&worker, source).imports.len())
    });
    check(&super::factory::new(GoNamesService, QuietKit));
    check_reader_selection();
}
