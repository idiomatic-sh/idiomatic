//! What every `syntax` adapter must pass.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::ParserScratch;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort as _};
use ryo_language::{Count, FileColumns, Position, SourcePath};

/// What a row of the contract is given: CSS text.
type Input = &'static str;
/// Whether the tree is well-formed: one root, and every element's parent lies within the tree.
type Value = bool;
/// A syntax port refuses nothing: the parser recovers from what it cannot read.
type Failure = ();

/// The contract's rows: a name, one case word, an input and the expected value or error variant. Every implementation runs them.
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
];

/// Whether `table` is a tree: the first element is its own parent, and every other element has a parent among the elements.
fn well_formed(table: &FileColumns) -> bool {
    let count = u32::try_from(usize::from(ryo_language::FileSummary::from(table).elements))
        .unwrap_or(u32::MAX);
    count > 0
        && (0_u32..count).map(Position::from).all(|at| {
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
    run(CASES, Word::Succeeds, |text| {
        Ok(with_table(
            crate::fixtures::contract::QuietKit,
            adapter,
            text,
            well_formed,
        ))
    });
    check_reuse(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// What `look` says of the file tree the adapter walks `text` into.
fn with_table<T, I>(
    kit: I,
    adapter: &impl SyntaxOutboundPort<I, Scratch = ParserScratch>,
    text: &str,
    look: impl FnOnce(&FileColumns) -> T,
) -> T
where
    I: ryo_language::Instruments,
{
    let mut table =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(kit));
    let mut scratch = ParserScratch::default();
    let builder = ryo_language::TreeRead::writer(&mut table, Count::from(64_usize));
    read(
        adapter,
        &mut *builder,
        &request(text.as_bytes(), SourcePath::from("a.css")),
        &mut scratch,
    );
    look(ryo_language::TreeRead::finished(builder).as_ref())
}

/// Every element of the tree the adapter walks `source` into, in preorder: its kind and the text it spans.
#[must_use = "discarding the collected elements drops test assertions"]
pub(crate) fn elements_of<I>(
    kit: I,
    adapter: &impl SyntaxOutboundPort<I, Scratch = ParserScratch>,
    source: &str,
) -> Vec<(Kind, String)>
where
    I: ryo_language::Instruments,
{
    with_table(kit, adapter, source, |table| {
        let mut found = Vec::new();
        let mut pending = vec![Position::from(0_u32)];
        while let Some(at) = pending.pop() {
            let span = ryo_language::Element::from((table, at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
            found.push((
                kind_of(ryo_language::Element::from((table, at)).kind),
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

/// Construct a CSS walk request for parser checks.
pub(crate) fn request<'a>(source: &'a [u8], path: SourcePath<'a>) -> ryo_language::WalkRequest<'a> {
    ryo_language::WalkRequest {
        path,
        file: ryo_language::FileId::from(0_u32),
        source: ryo_language::ByteSlice::from(source),
        fields: ryo_language::FieldRequest::Wanted,
    }
}

/// Bind the writer and scratch for a single file.
pub(crate) fn read<I, S>(
    parser: &S,
    builder: &mut impl ryo_language::TreeRead,
    request: &ryo_language::WalkRequest<'_>,
    scratch: &mut ParserScratch,
) where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
{
    S::Reader::from((parser, builder, scratch))
        .read(request)
        .expect("CSS recovers malformed input");
}

/// A malformed file clears previous comments and cannot taint the next file.
fn check_reuse(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
) {
    use crate::domain::extras::types::Extra;
    use crate::domain::file_view::types::{TextIndex, TextRange};
    use crate::domain::nodes::types::Node;
    use crate::fixtures::contract::QuietKit;
    use ryo_language::SyntaxAcceptance;
    let mut scratch = ParserScratch::default();
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    for (source, extra, decoded, acceptance, errors) in [
        (
            b"/*first*/".as_slice(),
            Extra::Comment,
            "first",
            SyntaxAcceptance::Accepted,
            0_usize,
        ),
        (b"\xff", Extra::Error, "", SyntaxAcceptance::Rejected, 1),
        (
            b"/*ok*/",
            Extra::Comment,
            "ok",
            SyntaxAcceptance::Accepted,
            0,
        ),
    ] {
        let builder = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
        read(
            adapter,
            &mut *builder,
            &request(source, SourcePath::from("a.css")),
            &mut scratch,
        );
        let table = ryo_language::TreeRead::finished(builder).as_ref();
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
        for (index, kind) in [
            (0_u32, Kind::Node(Node::Stylesheet)),
            (1_u32, Kind::Extra(extra)),
        ] {
            let at = Position::from(index);
            assert_eq!(kind_of(ryo_language::Element::from((table, at)).kind), kind);
            assert_eq!(
                ryo_language::Element::from((table, at)).parent,
                Position::from(0_u32)
            );
            let span = ryo_language::Element::from((table, at)).span;
            assert_eq!(u32::from(span.start), 0);
            assert_eq!(usize::try_from(u32::from(span.end)), Ok(source.len()));
        }
        let span = ryo_language::Element::from((table, Position::from(1_u32))).span;
        let expected = (!decoded.is_empty()).then_some(TextRange {
            start: TextIndex(0),
            end: TextIndex(decoded.len()),
        });
        assert_eq!(scratch.decodings.places.get(&span).copied(), expected);
        assert_eq!(scratch.decodings.text.0, decoded);
        assert_eq!(
            scratch.decodings.places.len(),
            usize::from(!decoded.is_empty())
        );
    }
}
