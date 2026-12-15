//! Tests for `FileViewService`.

use super::interface::FileViewServicePort;
use super::types::GoFillScratch;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use ryo_language::{FrozenDictionary, TextBytes};

/// Scenarios exercising `FileViewService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Interns a word through `WalkWords` and reuses the dotted scratch buffer.
    WordsReuse,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("words_interns_and_shares_dotted_buffer"),
    word: Word::Succeeds,
    input: || Scenario::WordsReuse,
    expect: Expect::Value("ok"),
}];

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::WordsReuse => {
            let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
            let base = FrozenDictionary::default();
            let mut dictionary = ryo_language::Dictionaries::layer(&dictionaries, &base);
            let mut scratch = GoFillScratch::default();
            let words = super::factory::new(
                QuietKit,
                ryo_language::CellsService,
                ryo_language::Cells::node_id,
            )
            .words(&mut dictionary, &mut scratch);
            let first = ryo_language::Dictionaries::intern(
                &dictionaries,
                &mut words.dictionary.borrow_mut(),
                TextBytes::from(b"fmt.Println".as_slice()),
            );
            let second = ryo_language::Dictionaries::intern(
                &dictionaries,
                &mut words.dictionary.borrow_mut(),
                TextBytes::from(b"fmt.Println".as_slice()),
            );
            words.dotted.borrow_mut().0.push_str("fmt.Println");
            if first == second && words.dotted.borrow().0 == "fmt.Println" {
                Ok("ok")
            } else {
                Err(())
            }
        }
    }
}

fn check<I>(service: &impl FileViewServicePort<I>, storage: I)
where
    I: ryo_language::Instruments,
{
    use super::types::WalkedTree;
    use crate::domain::language::types::GoFileKind;
    use ryo_language::{FileId, FileTrees as _, TreeWrite as _};

    let mut table = ryo_language::testing::trees::factory::new(storage.clone()).empty();
    let writer = ryo_language::TreeRead::writer(&mut table, 3.into());
    writer.enter_node(1.into(), 0.into(), 0_u32.into());
    writer.token(2.into(), 0.into(), 3_u32.into(), 5_u32.into());
    writer.leave_node(5_u32.into());
    let tree = WalkedTree {
        table: ryo_language::TreeRead::finished(writer).as_ref(),
        source: b"a\r\nbc".as_slice().into(),
        file: FileId::from(7_u32),
    };
    let mut scratch = GoFillScratch::default();
    assert_eq!(
        service
            .open(tree, &mut scratch, GoFileKind::Module)
            .file_kind,
        GoFileKind::Module
    );
    let mut dictionary = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(storage),
        &FrozenDictionary::default(),
    );
    scratch.dotted.0.push_str("pkg");
    let mut expected = super::types::DottedBuffer("pkg".to_owned());
    assert_eq!(
        service.words(&mut dictionary, &mut scratch).dotted,
        std::cell::RefCell::new(&mut expected)
    );
    let root = ryo_language::SourceLocationRow {
        id: ryo_language::NodeId::from(107_u64),
        file: FileId::from(7_u32),
        span: ryo_language::ByteSpan {
            start: 0_u32.into(),
            end: 5_u32.into(),
        },
        start_line: 1_i64.into(),
        end_line: 2_i64.into(),
        start_byte: 0_i64.into(),
        end_byte: 5_i64.into(),
        start_column: 0_i64.into(),
        end_column: 2_i64.into(),
    };
    let token = ryo_language::SourceLocationRow {
        id: ryo_language::NodeId::from(108_u64),
        span: ryo_language::ByteSpan {
            start: 3_u32.into(),
            end: 5_u32.into(),
        },
        start_line: 2_i64.into(),
        start_byte: 3_i64.into(),
        ..root
    };
    assert_eq!(
        service
            .source_location_rows(&tree, &mut scratch.line_starts)
            .collect::<Vec<_>>(),
        [root, token]
    );
}

/// Make a bypass of the injected encoder visible in both row identifiers.
fn numbered(
    base: u64,
    file: ryo_language::FileId,
    at: ryo_language::Position,
) -> ryo_language::NodeId {
    ryo_language::NodeId::from(base + u64::from(u32::from(file)) + u64::from(u32::from(at)))
}

#[test]
fn succeeds() {
    check(
        &super::factory::new(QuietKit, 100_u64, |base, file, at| {
            numbered(*base, file, at)
        }),
        QuietKit,
    );
    let probe = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::file_view::service::LocationWriter.source_location_rows"
    ));
    probe
        .verify_once(|| {
            check(
                &super::factory::new(probe.worker(), 100_u64, |base, file, at| {
                    numbered(*base, file, at)
                }),
                probe.storage(),
            );
        })
        .expect("the view uses the worker recorder through the last row");
    run(CASES, Word::Succeeds, subject);
}
