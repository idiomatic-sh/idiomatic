//! Check `numeric_literal` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::FileParts;
use crate::domain::model::types::ReadIndexes;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;
use crate::fixtures::contract::{Collect, QuietKit};
use crate::inbound::use_cases::walk::fixtures::{CountingKit, FillProbe};
use crate::outbound::syntax::fixtures::script;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as _;
use ryo_language::Missing;
use ryo_language::NumericLiteral;
use ryo_language::NumericLiteralRow;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::ReportText;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::concepts::fill_item::interface::FillItemServicePort as _;
use ryo_replay::PointProbe;
use std::sync::atomic::Ordering;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("numeric_literal_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "numeric_literal",
                include_str!("../../../../../../tests/fixtures/relations/numeric_literal/input.rs"),
            )
        },
        expect: Expect::Value(9),
    },
    Case {
        name: CaseName("comment_only_file_has_no_numeric_literal_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

/// Report unavailability after checking which file the worker lent to this writer.
struct UnreadNumbers;

impl NumericLiteralsServicePort for UnreadNumbers {
    fn numeric_literal_rows(
        &self,
        file: FileParts<'_>,
        _words: &mut Dictionary,
    ) -> impl Iterator<Item = Result<NumericLiteralRow, ReportText<'static>>> {
        assert_eq!(file.tree.file, FileId::from(17_u32));
        std::iter::once(Err(ReportText::from("numbers unavailable")))
    }
}

/// Fill the same file with either writer and observe the selected recorder.
fn fill_with(writer: impl NumericLiteralsServicePort + Send + Sync + 'static) -> Collect {
    let kit = CountingKit {
        point: Some(PointName::from(
            "ryo_rust::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem.fill",
        )),
        ..CountingKit::default()
    };
    let reader = super::factory::new(kit.clone(), writer);
    let piece = crate::scripted_tree!(SourceFile { Ident("example") });
    let (elements, mut symbols, text) = script::table_of(&piece);
    let mut model = ReadIndexes::default();
    let mut file = FileParts {
        tree: Tree {
            elements: &elements,
            source: ByteSlice::from(text.as_bytes()),
            file: FileId::from(17_u32),
        },
        symbols: &mut symbols,
        model: &mut model,
    };
    let mut words =
        ryo_provider_fixtures::dictionaries(kit.clone()).layer(&FrozenDictionary::default());
    let mut rows = Collect::default();
    assert_eq!(kit.enters.load(Ordering::Relaxed), 0);
    fill(&reader, &mut file, &mut words, &mut rows);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    rows
}

/// The production writer can read this file completely. The replacement reports its own cause.
fn check_writer_selection() {
    let writer = crate::domain::numeric_literals::factory::new(
        QuietKit,
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
        crate::lib_test::wiring::roles(
            QuietKit,
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        )
        .decoded,
    );
    assert_eq!(fill_with(writer).partials, []);
    assert_eq!(
        fill_with(UnreadNumbers).partials,
        [(
            Relation::NumericLiteral,
            "numbers unavailable".to_owned(),
            Missing::Any
        )]
    );
}

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::numeric_literal::item::",
        stringify!(NumericLiteralItem),
        ".fill"
    ));
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader = FillProbe::new(
        &worker,
        (point.storage()).clone(),
        FileTrees::empty(&ryo_provider_fixtures::trees(point.storage())),
    );
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.read::<NumericLiteral>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    check_writer_selection();
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

fn fill<T>(reader: &T, file: &mut FileParts<'_>, words: &mut Dictionary, rows: &mut Collect)
where
    T: for<'a> FillBindingServicePort<File<'a> = FileParts<'a>, Relation = NumericLiteral>,
{
    T::Reader::from((reader, rows, ())).fill(file, words);
}
