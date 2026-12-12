//! Unit cases for `WalkedDocumentsService`.

use super::interface::WalkedDocuments as _;
use super::service::WalkedDocumentsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{Decodings, TomlSyntax};
use crate::domain::file_view::{
    interface::FileView as _,
    service::FileViewService,
    types::{Modelled, TomlFile},
};
use crate::domain::model::types::TomlModel;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, FileTree, Offset, TreeWrite as _};

/// Case input type.
type Input = ();
/// Case value: `(mappings_count, entries_count, elements_count)`.
type Value = (usize, usize, usize);
/// Infallible unit test.
type Failure = ();

/// Table of `walked_documents` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("single_keyval_builds_root_mapping_and_one_entry"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((1, 1, 0)),
}];

/// Runs `WalkedDocumentsService::modelled` over a hand-built `a = 1` tree.
fn subject((): Input) -> Value {
    let mut file_tree = FileTree::default();
    let mut writer = ryo_language::writer(&mut file_tree, Count::from(32_usize));
    writer.enter_node(
        kind_bits(Kind::Node(Node::Toml)),
        field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        kind_bits(Kind::Node(Node::Keyval)),
        field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        kind_bits(Kind::Node(Node::Key)),
        field_bits(Field::Key),
        Offset::from(0_u32),
    );
    writer.token(
        kind_bits(Kind::Token(Token::UnquotedKey)),
        field_bits(Field::SimpleKey),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    writer.leave_node(Offset::from(1_u32));
    writer.token(
        kind_bits(Kind::Token(Token::KeyvalSep)),
        field_bits(Field::None),
        Offset::from(2_u32),
        Offset::from(3_u32),
    );
    writer.token(
        kind_bits(Kind::Token(Token::Integer)),
        field_bits(Field::Val),
        Offset::from(4_u32),
        Offset::from(5_u32),
    );
    writer.leave_node(Offset::from(5_u32));
    writer.leave_node(Offset::from(5_u32));
    let table = ryo_language::finished(&mut writer);
    let decodings = Decodings::default();
    let syntax = TomlSyntax {
        table,
        text: ByteSlice::from(b"a = 1".as_slice()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let mut model = TomlModel::default();
    let views = CountedReader {
        reader: FileViewService.opener(crate::fixtures::contract::QuietKit),
        calls: std::cell::Cell::new(0),
    };
    let mut file = TomlFile {
        views: &views,
        syntax,
        modelled: Modelled::Waiting,
        line_starts: &mut Vec::new(),
        model: &mut model,
    };
    assert_eq!(views.calls.get(), 0);
    let _first = WalkedDocumentsService.modelled(&mut file);
    assert_eq!(views.calls.get(), 1);
    let _again = WalkedDocumentsService.modelled(&mut file);
    assert_eq!(views.calls.get(), 1);
    (
        model.mappings.len(),
        model.entries.len(),
        model.elements.len(),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Delegates to the production reader and observes whether repeat fills use the cache.
struct CountedReader<R> {
    reader: R,
    calls: std::cell::Cell<usize>,
}

impl<R: crate::domain::walked_documents::interface::BuildDocument>
    crate::domain::walked_documents::interface::BuildDocument for CountedReader<R>
{
    fn build(&self, tree: &TomlSyntax<'_>, model: &mut TomlModel) {
        self.calls.set(self.calls.get() + 1);
        self.reader.build(tree, model);
    }
}
