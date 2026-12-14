//! Check `numeric_literal` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::FileParts;
use crate::domain::model::types::ReadIndexes;
use crate::domain::numeric_literals::interface::WriteNumbers;
use crate::domain::numeric_literals::service::{NumberWriter, NumericLiteralsService};
use crate::fixtures::contract::{Collect, QuietKit};
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{
    ByteSlice, CellsService, Dictionaries as _, Dictionary, DictionaryFactory, ElementReadsService,
    FileId, FillItem as _, FrozenDictionary, Instruments, Missing, NumericLiteral,
    NumericLiteralRow, PointName, Relation, ReportText, Rows, Tree,
};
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

/// Report the exact file the worker lent to this writer.
struct UnreadNumbers;

impl WriteNumbers for UnreadNumbers {
    fn numeric_literal_rows(
        &self,
        file: FileParts<'_>,
        _words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<NumericLiteralRow>,
    ) {
        rows.partial_at(
            file.tree.file,
            ReportText::from("numbers unavailable"),
            Missing::Any,
        );
    }
}

/// Fill the same file with either writer and observe the selected recorder.
fn fill_with(writer: impl WriteNumbers + Send + Sync + 'static) -> Collect {
    let kit = CountingKit {
        point: Some(PointName::from(
            "ryo_rust::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem.fill",
        )),
        ..CountingKit::default()
    };
    let reader = super::factory::new(kit.clone(), writer);
    let piece = crate::scripted_tree!(SourceFile { Ident("example") });
    let (elements, mut symbols, text) = table_of(&piece);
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
    let mut words = DictionaryFactory::new(kit.clone()).layer(&FrozenDictionary::default());
    let mut rows = Collect::default();
    assert_eq!(kit.enters.load(Ordering::Relaxed), 0);
    reader.fill(&mut file, &mut words, &mut rows);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    rows
}

/// The production writer can read this file completely. The replacement reports its own cause.
fn check_writer_selection() {
    let writer = NumberWriter::new(
        QuietKit,
        crate::factory::file_view(QuietKit, ElementReadsService),
        ElementReadsService,
        CellsService,
        NumericLiteralsService,
    );
    assert_eq!(fill_with(writer).partials_at, []);
    assert_eq!(
        fill_with(UnreadNumbers).partials_at,
        [(
            Relation::NumericLiteral,
            FileId::from(17_u32),
            "numbers unavailable".to_owned()
        )]
    );
}

fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::numeric_literal::item::",
        stringify!(NumericLiteralItem),
        ".fill"
    ));
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader =
        crate::inbound::use_cases::walk::fixtures::FillProbe::new(&worker, point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.read::<NumericLiteral>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    check_writer_selection();
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
