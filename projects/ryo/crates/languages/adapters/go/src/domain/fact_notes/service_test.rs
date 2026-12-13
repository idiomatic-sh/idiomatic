//! Tests for `FactNotesService`.

use super::interface::FactNotes as _;
use super::service::FactNotesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, Offset, finished, writer};

type Input = ();
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("extracts_decoded_import_path_from_import_spec"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("fmt"),
}];

fn subject((): Input) -> Result<Value, Failure> {
    let source = br#""f\x6dt""#;
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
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
    let note = FactNotesService::new(
        crate::fixtures::contract::QuietKit,
        crate::domain::go_names::service::GoNamesService,
    )
    .noted(&tree);
    let first = note
        .imports
        .first()
        .map(|item| item.path.0.as_ref())
        .unwrap_or_default();
    if first == "fmt" { Ok("fmt") } else { Err(()) }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
