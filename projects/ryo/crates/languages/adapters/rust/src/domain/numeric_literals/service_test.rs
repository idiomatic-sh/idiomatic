//! Numeric row extraction through the worker's selected decoder.
use super::interface::NumericLiteralsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::FileParts;
use crate::domain::model::types::ReadIndexes;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::decode::RewrittenNumber;
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::outbound::syntax::fixtures::script;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as _;
use ryo_language::PointName;
use ryo_language::ReportText;
use ryo_language::TextId;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::types::ByteSlice;
use std::sync::Arc;
use std::sync::atomic::Ordering;

type Input = &'static str;
type Value = Flag;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("worker_decoder_checks_significant_digits"),
    word: Word::Succeeds,
    input: || "1_0.5f64",
    expect: Expect::Value(Flag::Lowered),
}];

/// The scripted tree stores no properties, so only the replacement can read the number.
fn check(service: &impl NumericLiteralsServicePort) {
    let piece = crate::scripted_tree!(SourceFile { Literal { FloatNumber("1_0.5f64") } });
    let (elements, mut symbols, text) = script::table_of(&piece);
    let file = FileParts {
        tree: Tree {
            elements: &elements,
            source: ByteSlice::from(text.as_bytes()),
            file: FileId::from(0_u32),
        },
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
    assert_eq!(
        service
            .numeric_literal_rows(file, &mut words)
            .collect::<Vec<_>>(),
        [Err(ReportText::from(
            "a numeric literal the compiler refuses has no value"
        ))]
    );
}

fn subject(raw: Input) -> Value {
    let kit = CountingKit {
        point: Some(PointName::from(
            "ryo_rust::domain::numeric_literals::service::NumberWriter.numeric_literal_rows",
        )),
        ..CountingKit::default()
    };
    let service = super::factory::new(
        kit.clone(),
        crate::fixtures::contracts::file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            ryo_language::author::concepts::element_reads::factory::new(kit.clone()),
        ),
        ryo_language::author::concepts::element_reads::factory::new(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        RewrittenNumber {
            reads: ryo_language::author::concepts::element_reads::factory::new(kit.clone()),
            decoder: crate::lib_test::wiring::roles(
                kit.clone(),
                ryo_language::author::concepts::keys::factory::new(kit.clone()),
            )
            .decoded,
            writes: Arc::default(),
            checks: Arc::default(),
        },
    );
    let piece = crate::scripted_tree!(SourceFile { Literal { FloatNumber(raw) } });
    let (elements, mut symbols, text) = script::table_of(&piece);
    let file = FileParts {
        tree: Tree {
            elements: &elements,
            source: ByteSlice::from(text.as_bytes()),
            file: FileId::from(0_u32),
        },
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
    let rows = service.numeric_literal_rows(file, &mut words);
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 0);
    let [Ok(row)] = rows.collect::<Vec<_>>()[..] else {
        panic!("expected one numeric row")
    };
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    assert_eq!(
        <&[u8]>::from(ryo_language::TextBytes::from(
            &words[TextId::from(u32::from(row.kind))]
        )),
        b"float"
    );
    assert_eq!(
        <&[u8]>::from(ryo_language::TextBytes::from(
            &words[TextId::from(u32::from(row.value))]
        )),
        b"10.500"
    );
    assert_eq!((u32::from(row.span.start), u32::from(row.span.end)), (0, 8));
    row.exact_digits
}

#[test]
fn succeeds() {
    check(&super::factory::new(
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
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
