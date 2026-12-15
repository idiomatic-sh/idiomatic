//! What every `syntax` adapter must pass.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{JsonScratch, ParserScratch};
use crate::domain::syntax::types::{Dialect, Kind};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort as _};
use ryo_language::{Count, FileColumns, Position, TreeRead as _};

/// Match the dialect using the same path rules as the production walk.
pub(crate) fn request(source: &[u8], dialect: Dialect) -> ryo_language::WalkRequest<'_> {
    ryo_language::WalkRequest {
        path: ryo_language::SourcePath::from(match dialect {
            Dialect::Jsonc => "a.jsonc",
            Dialect::Strict => "a.json",
        }),
        file: ryo_language::FileId::from(0_u32),
        source: ryo_language::ByteSlice::from(source),
        fields: ryo_language::FieldRequest::Wanted,
    }
}

/// Bind one output writer before reading a file.
pub(crate) fn read<I, S>(
    parser: &S,
    writer: &mut impl ryo_language::TreeRead,
    request: &ryo_language::WalkRequest<'_>,
    scratch: &mut JsonScratch,
) where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
{
    S::Reader::from((parser, writer, &mut scratch.parser))
        .read(request)
        .expect("the fixture parser recovers malformed files");
}

/// What a row of the contract is given: json text.
type Input = &'static str;
/// Whether the table is a tree: one root, and every element's subtree inside its parent's.
type Value = bool;
/// A syntax port refuses nothing: the parser recovers from what it cannot read.
type Failure = ();

/// The contract's rows: a name, one case word, an input and the expected value or error variant.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_line_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "a\n",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("an_empty_file_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("an_object_with_an_array_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "{\"a\": [1, true, null, \"s\"], \"b\": {}}\n",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_file_the_library_cannot_read_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "{\"a\": [1, }",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("comments_and_trailing_commas_give_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "// c\n{\"a\": [1,], /* b */}\n",
        expect: Expect::Value(true),
    },
];

/// Whether `table` is a tree: the first element is its own parent, and every other element has a
/// parent among the elements.
fn well_formed(table: &FileColumns) -> bool {
    let count = u32::try_from(usize::from(ryo_language::FileSummary::from(table).elements))
        .unwrap_or(u32::MAX);
    count > 0
        && (0..count).map(Position::from).all(|at| {
            let parent = ryo_language::Element::from((table, at)).parent;
            if at == Position::from(0_u32) {
                parent == at
            } else {
                parent != at && u32::from(parent) < count
            }
        })
}

/// Runs the contract's rows against one implementation: the fake, or an adapter.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub(crate) fn check(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
) {
    use crate::domain::nodes::types::Node;
    use crate::domain::tokens::types::Token;
    use ryo_language::SyntaxAcceptance;
    for dialect in [Dialect::Strict, Dialect::Jsonc] {
        run(CASES, Word::Succeeds, |text| {
            Ok(with_table(
                crate::fixtures::contract::QuietKit,
                adapter,
                text,
                dialect,
                well_formed,
            ))
        });
    }
    for (source, token, acceptance, errors) in [
        ("null", Token::Null, SyntaxAcceptance::Accepted, 0_usize),
        ("]", Token::EndArray, SyntaxAcceptance::Rejected, 1_usize),
    ] {
        with_table(
            crate::fixtures::contract::QuietKit,
            adapter,
            source,
            Dialect::Strict,
            |table| {
                assert_eq!(
                    ryo_language::FileSummary::from(table).acceptance,
                    acceptance
                );
                assert_eq!(
                    usize::from(ryo_language::FileSummary::from(table).errors),
                    errors
                );
                assert_eq!(
                    usize::from(ryo_language::FileSummary::from(table).elements),
                    2
                );
                for (index, kind) in [Kind::Node(Node::JsonText), Kind::Token(token)]
                    .into_iter()
                    .enumerate()
                {
                    let at = Position::from(u32::try_from(index).expect("two elements"));
                    assert_eq!(
                        Kind::from(ryo_language::Element::from((table, at)).kind),
                        kind
                    );
                    assert_eq!(
                        ryo_language::Element::from((table, at)).parent,
                        Position::from(0_u32)
                    );
                    let span = ryo_language::Element::from((table, at)).span;
                    assert_eq!(u32::from(span.start), 0);
                    assert_eq!(usize::try_from(u32::from(span.end)), Ok(source.len()));
                }
            },
        );
    }
    check_reuse(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// What `look` says of the file tree the adapter walks `text` into.
fn with_table<T, I>(
    kit: I,
    adapter: &impl SyntaxOutboundPort<I, Scratch = ParserScratch>,
    text: &str,
    dialect: Dialect,
    look: impl FnOnce(&FileColumns) -> T,
) -> T
where
    I: ryo_language::Instruments,
{
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(kit));
    let builder = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    read(
        adapter,
        &mut *builder,
        &request(text.as_bytes(), dialect),
        &mut JsonScratch::default(),
    );
    look(ryo_language::TreeRead::finished(builder).as_ref())
}

/// Every element of the table the adapter walks `source` into, in the order of the tree (each
/// before its children): its kind and the text it spans.
#[must_use = "returns the pre-order sequence of syntax kinds and spanned text"]
pub(crate) fn elements_of<I>(
    kit: I,
    adapter: &impl SyntaxOutboundPort<I, Scratch = ParserScratch>,
    source: &str,
    dialect: Dialect,
) -> Vec<(Kind, String)>
where
    I: ryo_language::Instruments,
{
    with_table(kit, adapter, source, dialect, |table| {
        let mut found = Vec::new();
        let mut pending = vec![Position::from(0_u32)];
        while let Some(at) = pending.pop() {
            let span = ryo_language::Element::from((table, at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
            found.push((
                Kind::from(ryo_language::Element::from((table, at)).kind),
                source.get(start..end).unwrap_or_default().to_owned(),
            ));
            pending.extend(
                ryo_language::Element::from((table, at))
                    .children
                    .iter()
                    .rev()
                    .copied(),
            );
        }
        found
    })
}

/// The same worker can read, recover and read again without retaining earlier strings.
fn check_reuse(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
) {
    use crate::fixtures::contract::QuietKit;
    let mut scratch = JsonScratch::default();
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    for (source, decoded, count) in [
        (
            r#""a\nb""#,
            "a
b",
            1_usize,
        ),
        ("}", "", 0),
        (r#""ok""#, "ok", 1),
    ] {
        let builder = ryo_language::TreeRead::writer(&mut tree, Count::from(19_usize));
        read(
            adapter,
            &mut *builder,
            &request(source.as_bytes(), Dialect::Strict),
            &mut scratch,
        );
        assert_eq!(
            usize::from(ryo_language::TreeRead::finished(builder).element_count()),
            2
        );
        assert_eq!(scratch.parser.open.len(), 0);
        let state = &scratch.parser.decodings;
        assert_eq!(state.text.0, decoded);
        assert_eq!(state.places.len(), count);
    }
}
