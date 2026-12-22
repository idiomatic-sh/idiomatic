//! Tests for `FileViewService`.

use super::interface::FileViewServicePort;
use super::types::{DottedBuffer, GoFillScratch, WalkedTree};
use super::types::{GoFile, WalkWords};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::language::types::GoFileKind;
use crate::fixtures::contract::QuietKit;
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::SourceLocationRow;
use ryo_language::TextBytes;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as _;
use ryo_replay::PointProbe;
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
            let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
            let base = FrozenDictionary::default();
            let mut dictionary = Dictionaries::layer(&dictionaries, &base);
            let mut scratch = GoFillScratch::default();
            let words = WalkWords::from((&mut dictionary, &mut scratch));
            let first = Dictionaries::intern(
                &dictionaries,
                &mut words.dictionary.borrow_mut(),
                TextBytes::from(b"fmt.Println".as_slice()),
            );
            let second = Dictionaries::intern(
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
    I: Instruments,
{
    let mut table = ryo_provider_fixtures::trees(storage.clone()).empty();
    let writer = TreeRead::writer(&mut table, 3.into());
    writer.enter_node(1.into(), 0.into(), 0_u32.into());
    writer.token(2.into(), 0.into(), 3_u32.into(), 5_u32.into());
    writer.leave_node(5_u32.into());
    let tree = WalkedTree {
        lexical: None,
        table: TreeRead::finished(writer).as_ref(),
        source: b"a\r\nbc".as_slice().into(),
        file: FileId::from(7_u32),
    };
    let mut scratch = GoFillScratch::default();
    assert_eq!(
        GoFile::from((tree, &mut scratch, GoFileKind::Module)).file_kind,
        GoFileKind::Module
    );
    let mut dictionary = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(storage),
        &FrozenDictionary::default(),
    );
    scratch.dotted.0.push_str("pkg");
    let mut expected = DottedBuffer("pkg".to_owned());
    assert_eq!(
        WalkWords::from((&mut dictionary, &mut scratch)).dotted,
        std::cell::RefCell::new(&mut expected)
    );
    let root = SourceLocationRow {
        id: NodeId::from(107_u64),
        file: FileId::from(7_u32),
        span: ByteSpan {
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
    let token = SourceLocationRow {
        id: NodeId::from(108_u64),
        span: ByteSpan {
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
fn numbered(base: u64, file: FileId, at: Position) -> NodeId {
    NodeId::from(base + u64::from(u32::from(file)) + u64::from(u32::from(at)))
}

#[test]
fn succeeds() {
    check(
        &super::factory::new(QuietKit, 100_u64, |base, file, at| {
            numbered(*base, file, at)
        }),
        QuietKit,
    );
    let probe = PointProbe::new(concat!(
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
    cases::run(CASES, Word::Succeeds, subject);
}
