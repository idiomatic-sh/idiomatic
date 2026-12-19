//! Unit cases for `WalkedDocumentsService`.
use super::interface::WalkedDocumentsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::interface::{FileViewReadServicePort as _, FileViewServicePort as _};
use crate::domain::file_view::types::{
    DecodedSlice, Decodings, Modelled, TomlFile, TomlScratch, TomlSyntax,
};
use crate::domain::key_slots::types::KeyText;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::{EntryFact, Readability, TomlModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::{documents, file_view, key_slots, model};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::contract;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::ValueKind;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as _;
use ryo_replay::PointProbe;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A one-key source, its value token, end offset and parser-provided decodings.
type Input = (&'static [u8], Token, u32, Decodings);
/// Mapping, entry and element counts, plus the value classification.
type Value = (usize, usize, usize, Option<(ValueKind, Readability)>);
/// Infallible unit test.
type Failure = ();

/// Strings keep their token and spelling even when decoding failed.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("single_keyval_builds_root_mapping_and_one_entry"),
        word: Word::Succeeds,
        input: || (b"a = 1", Token::Integer, 5, Decodings::default()),
        expect: Expect::Value((1, 1, 0, Some((ValueKind::Integer, Readability::Readable)))),
    },
    Case {
        name: CaseName("undecoded_string_retains_the_entry_and_reports_it_as_unreadable"),
        word: Word::Succeeds,
        input: || (br#"a = "\q""#, Token::BasicString, 8, Decodings::default()),
        expect: Expect::Value((1, 1, 0, Some((ValueKind::String, Readability::Unreadable)))),
    },
    Case {
        name: CaseName("decoded_empty_string_is_readable"),
        word: Word::Succeeds,
        input: || {
            let mut decodings = Decodings::default();
            file_view::factory::new(
                QuietKit,
                ryo_provider_fixtures::dictionaries(QuietKit),
                ryo_provider_fixtures::cells(QuietKit),
            )
            .record(
                &mut decodings,
                Offset::from(4_u32),
                Offset::from(6_u32),
                DecodedSlice(""),
            );
            (br#"a = """#, Token::BasicString, 6, decodings)
        },
        expect: Expect::Value((1, 1, 0, Some((ValueKind::String, Readability::Readable)))),
    },
];

/// Build one key-value tree with the same token and decoding contract as the parser.
fn subject((text, token, end, decodings): Input) -> Value {
    let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = TreeRead::writer(&mut file_tree, Count::from(32_usize));
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Toml)),
        FieldCode::from(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Keyval)),
        FieldCode::from(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Key)),
        FieldCode::from(Field::Key),
        Offset::from(0_u32),
    );
    writer.token(
        syntax_types::kind_bits(Kind::Token(Token::UnquotedKey)),
        FieldCode::from(Field::SimpleKey),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    writer.leave_node(Offset::from(1_u32));
    writer.token(
        syntax_types::kind_bits(Kind::Token(Token::KeyvalSep)),
        FieldCode::from(Field::None),
        Offset::from(2_u32),
        Offset::from(3_u32),
    );
    writer.token(
        syntax_types::kind_bits(Kind::Token(token)),
        FieldCode::from(Field::Val),
        Offset::from(4_u32),
        Offset::from(end),
    );
    writer.leave_node(Offset::from(end));
    writer.leave_node(Offset::from(end));
    let table = TreeRead::finished(writer).as_ref();
    let syntax = TomlSyntax {
        table,
        text: ByteSlice::from(text),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let mut model = TomlModel::default();
    let view = file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let reader = super::factory::new(
        QuietKit,
        view.clone(),
        documents::factory::new(QuietKit, view.clone()),
        key_slots::factory::new(QuietKit),
        CountedReset {
            calls: Arc::clone(&calls),
            model: model::factory::new(QuietKit, key_slots::factory::new(QuietKit)),
        },
    );
    let mut file = TomlFile {
        syntax,
        modelled: Modelled::Waiting,
        line_starts: &mut Vec::new(),
        model: &mut model,
    };
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    let _first = reader.modelled(&mut file);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let _again = reader.modelled(&mut file);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    (
        model.mappings.len(),
        model.entries.len(),
        model.elements.len(),
        model.entries.first().map(|entry| {
            assert_eq!(view.written(&syntax, entry.occurrence).0, "a");
            assert_eq!(
                entry.value.map(|at| view.written(&syntax, at).0.as_bytes()),
                text.get(4..)
            );
            (entry.kind, entry.readability)
        }),
    )
}

/// Compare key text and the complete set of entries for a single assignment.
fn check<I>(service: &impl WalkedDocumentsServicePort<I>, storage: I)
where
    I: Instruments,
{
    let view = file_view::factory::new(
        storage.clone(),
        ryo_provider_fixtures::dictionaries(storage.clone()),
        ryo_provider_fixtures::cells(storage.clone()),
    );
    let syntax = crate::fixtures::contracts::build_syntax(storage.clone(), view.clone());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(storage));
    let writer = TreeRead::writer(&mut tree, Count::from(32_usize));
    let mut parser_scratch = syntax.scratch();
    let mut scratch = TomlScratch::default();
    let source = b"a=1";
    let request = contract::request(source);
    contract::read(&syntax, writer, &request, &mut parser_scratch);
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch).open(
        TreeRead::finished(writer).as_ref(),
        &parser_scratch.decodings,
        &request,
    );
    let key = Position::from(3_u32);
    assert_eq!(file.modelled, Modelled::Waiting);
    assert_eq!(view.key_text(&file.syntax, key), KeyText("a"));
    assert_eq!(file.modelled, Modelled::Waiting);
    let expected = vec![EntryFact {
        occurrence: key,
        kind: ValueKind::Integer,
        owner: Position::from(0_u32),
        ordinal: Integer::from(0_i64),
        value: Some(Position::from(5_u32)),
        readability: Readability::Readable,
    }];
    assert_eq!(service.modelled(&mut file).model.entries, expected);
    assert_eq!(file.modelled, Modelled::Done);
    assert_eq!(service.modelled(&mut file).model.entries, expected);
}

#[test]
fn succeeds() {
    let view = file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
    );
    check(
        &super::factory::new(
            QuietKit,
            view.clone(),
            documents::factory::new(QuietKit, view),
            key_slots::factory::new(QuietKit),
            model::factory::new(QuietKit, key_slots::factory::new(QuietKit)),
        ),
        QuietKit,
    );
    let point = PointProbe::new("ryo_toml::domain::walked_documents::service::FileViews.build");
    let measured_view = file_view::factory::new(
        point.worker(),
        ryo_provider_fixtures::dictionaries(point.worker()),
        ryo_provider_fixtures::cells(point.worker()),
    );
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    measured_view.clone(),
                    documents::factory::new(point.worker(), measured_view),
                    key_slots::factory::new(point.worker()),
                    model::factory::new(point.worker(), key_slots::factory::new(point.worker())),
                ),
                point.storage(),
            );
        })
        .expect("only the first demand builds the document");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Observe the injected reset on the first model demand.
#[derive(Clone)]
struct CountedReset<M> {
    model: M,
    calls: Arc<AtomicUsize>,
}
impl<M: ModelServicePort> ModelServicePort for CountedReset<M> {
    fn clear(&self, model: &mut TomlModel) {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.model.clear(model);
    }
}
