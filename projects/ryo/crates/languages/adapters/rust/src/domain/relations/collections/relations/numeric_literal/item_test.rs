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
use ryo_language::{
    ByteSlice, CellsService, Dictionaries as _, Dictionary, ElementReadsService, FileId, FileTrees,
    FillItem as _, FrozenDictionary, Missing, NumericLiteral, NumericLiteralRow, PointName,
    ProjectInputsServicePort as _, Relation, ReportText, Tree,
};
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
    let mut words = ryo_language::testing::dictionaries::factory::new(kit.clone())
        .layer(&FrozenDictionary::default());
    let mut rows = Collect::default();
    assert_eq!(kit.enters.load(Ordering::Relaxed), 0);
    reader.fill(&mut file, &mut words, &mut rows);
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
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ElementReadsService,
        ),
        ElementReadsService,
        CellsService,
        ryo_language::factory::new(QuietKit).decoded(),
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
        FileTrees::empty(&ryo_language::testing::trees::factory::new(point.storage())),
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
