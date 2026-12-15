//! What every `syntax` adapter must pass.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::ParserScratch;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort as _};
use ryo_language::{Count, FileColumns, Position};

/// Bind a reader to one fixture and lend it the worker's buffers.
pub(crate) fn read<I, S>(
    adapter: &S,
    source: &[u8],
    builder: &mut impl ryo_language::TreeRead,
    scratch: &mut ParserScratch,
) where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
{
    let request = ryo_language::WalkRequest {
        path: ryo_language::SourcePath::from("fixture.md"),
        source: source.into(),
        file: ryo_language::FileId::from(0_u32),
        fields: ryo_language::FieldRequest::Wanted,
    };
    S::Reader::from((adapter, builder, scratch))
        .read(&request)
        .expect("recoverable Markdown");
}

/// What a row of the contract is given: Markdown text.
type Input = &'static str;
/// Whether the tree is well-formed: one root, and every element's parent is in range.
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
    run(CASES, Word::Succeeds, |text| {
        Ok(with_table(adapter, text, well_formed))
    });
    reuse(adapter);
    valid_prefix(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// What `look` says of the file tree the adapter walks `text` into.
fn with_table<T>(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
    text: &str,
    look: impl FnOnce(&FileColumns) -> T,
) -> T {
    let mut table = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let builder = ryo_language::TreeRead::writer(&mut table, Count::from(64_usize));
    read(
        adapter,
        text.as_bytes(),
        &mut *builder,
        &mut ParserScratch::default(),
    );
    look(ryo_language::TreeRead::finished(builder).as_ref())
}

/// Every element of the tree the adapter walks `source` into, in preorder: its kind and the
/// text it spans.
#[must_use = "discarding the returned value drops computed elements"]
pub(crate) fn elements_of(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
    source: &str,
) -> Vec<(Kind, String)> {
    with_table(adapter, source, |table| {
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

/// The same writer storage handles a malformed file between two valid documents.
fn reuse(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
) {
    use crate::domain::extras::types::Extra;
    use crate::domain::nodes::types::Node;
    use crate::fixtures::contract::QuietKit;
    use ryo_language::SyntaxAcceptance::{Accepted, Rejected};
    let mut table =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let mut scratch = ParserScratch::default();
    for (bytes, acceptance, leaf, errors) in [
        ("café".as_bytes(), Accepted, Kind::Node(Node::Text), 0_usize),
        (&b"\xff"[..], Rejected, Kind::Extra(Extra::Error), 1),
        (&b"x"[..], Accepted, Kind::Node(Node::Text), 0),
    ] {
        scratch.decodings.text.0.push_str("prior file");
        scratch.walk.definition_labels.0.push_str("prior label");
        scratch
            .walk
            .definitions
            .push(crate::domain::file_view::types::DefinitionRecord {
                start: 0_u32.into(),
                end: 1_u32.into(),
                label: crate::domain::file_view::types::TextSlice {
                    start: 0_usize.into(),
                    end: 1_usize.into(),
                },
            });
        scratch.walk.pending_state = crate::domain::file_view::types::PendingCarry::Carrying;
        let _old = scratch.decodings.places.insert(
            crate::domain::file_view::types::TokenSpan {
                start: 0_u32.into(),
                end: 5_u32.into(),
            },
            crate::domain::file_view::types::TextSlice {
                start: 0_usize.into(),
                end: 5_usize.into(),
            },
        );
        let builder = ryo_language::TreeRead::writer(&mut table, Count::from(64_usize));
        read(adapter, bytes, &mut *builder, &mut scratch);
        let tree = ryo_language::TreeRead::finished(builder).as_ref();
        assert_eq!(ryo_language::FileSummary::from(tree).acceptance, acceptance);
        assert_eq!(
            usize::from(ryo_language::FileSummary::from(tree).errors),
            errors
        );
        let last = if errors == 0 { 2_u32 } else { 1 };
        assert_eq!(
            usize::from(ryo_language::FileSummary::from(tree).elements),
            usize::try_from(last + 1).expect("small tree")
        );
        let first_child = if errors == 0 {
            Kind::Node(Node::Paragraph)
        } else {
            Kind::Extra(Extra::Error)
        };
        assert_eq!(
            kind_of(ryo_language::Element::from((tree, Position::from(1_u32))).kind),
            first_child
        );
        for n in 0..=last {
            let at = Position::from(n);
            assert_eq!(
                u32::from(ryo_language::Element::from((tree, at)).parent),
                n.saturating_sub(1)
            );
            let span = ryo_language::Element::from((tree, at)).span;
            assert_eq!(
                (u32::from(span.start), u32::from(span.end)),
                (0, u32::try_from(bytes.len()).expect("small fixture"))
            );
        }
        assert_eq!(
            kind_of(ryo_language::Element::from((tree, Position::from(0_u32))).kind),
            Kind::Node(Node::Root)
        );
        assert_eq!(
            kind_of(ryo_language::Element::from((tree, Position::from(last))).kind),
            leaf
        );
        assert_eq!(scratch.decodings.text.0, "");
        assert_eq!(scratch.decodings.places.len(), 0);
        assert_eq!(scratch.walk.definition_labels.0, "");
        assert_eq!(scratch.walk.definitions.len(), 0);
        assert_eq!(
            scratch.walk.pending_state,
            crate::domain::file_view::types::PendingCarry::Empty
        );
        assert_eq!(scratch.walk.numbered_open.len(), 0);
        assert_eq!(scratch.walk.sections.len(), 0);
        assert_eq!(scratch.walk.open.len(), 0);
    }
}

/// A bad byte must not erase the complete text before it.
fn valid_prefix(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
) {
    use crate::fixtures::contract::QuietKit;
    let mut storage =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let builder = ryo_language::TreeRead::writer(&mut storage, Count::from(64_usize));
    read(
        adapter,
        b"ab\xffcd",
        &mut *builder,
        &mut ParserScratch::default(),
    );
    let tree = ryo_language::TreeRead::finished(builder).as_ref();
    assert_eq!(
        usize::from(ryo_language::FileSummary::from(tree).elements),
        4
    );
    assert_eq!(usize::from(ryo_language::FileSummary::from(tree).errors), 1);
    assert_eq!(
        ryo_language::FileSummary::from(tree).acceptance,
        ryo_language::SyntaxAcceptance::Rejected
    );
    for (n, start, end, parent, kind) in [
        (
            1_u32,
            0,
            2,
            0,
            Kind::Node(crate::domain::nodes::types::Node::Paragraph),
        ),
        (
            2_u32,
            0,
            2,
            1,
            Kind::Node(crate::domain::nodes::types::Node::Text),
        ),
        (
            3_u32,
            2,
            5,
            0,
            Kind::Extra(crate::domain::extras::types::Extra::Error),
        ),
    ] {
        let at = Position::from(n);
        assert_eq!(kind_of(ryo_language::Element::from((tree, at)).kind), kind);
        assert_eq!(
            u32::from(ryo_language::Element::from((tree, at)).parent),
            parent
        );
        let span = ryo_language::Element::from((tree, at)).span;
        assert_eq!((u32::from(span.start), u32::from(span.end)), (start, end));
    }
}
