//! Tests for `ModfileService`.

use super::interface::ModfileServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::modfile::interface::ModuleReadServicePort as _;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileSummary;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::{TokenDemand, TokenState, TokenText};
type Input = &'static str;
type Value = (usize, usize);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reads_module_and_require_block_without_diagnostics"),
        word: Word::Succeeds,
        input: || "module example.com/app\n\nrequire (\n\texample.com/a v1.0.0\n)\n",
        expect: Expect::Value((4, 0)),
    },
    Case {
        name: CaseName("unclosed_require_block_emits_one_diagnostic"),
        word: Word::Succeeds,
        input: || "module example.com/app\nrequire (\n\texample.com/a v1.0.0\n",
        expect: Expect::Value((4, 1)),
    },
];

fn subject(source: Input) -> Value {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    read(
        &super::factory::new(QuietKit),
        out,
        ByteSlice::from(source.as_bytes()),
    );
    let built = TreeRead::finished(builder).as_ref();
    (
        usize::from(FileSummary::from(built).nodes),
        usize::from(FileSummary::from(built).errors),
    )
}

/// A one-word manifest has a file, a line and one word.
fn check(service: &impl ModfileServicePort) {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    read(service, writer, ByteSlice::from(b"module".as_slice()));
    let built = writer.finished();
    assert_eq!(
        built.kind_codes(),
        [Extra::ModFile, Extra::ModLine, Extra::ModWord]
            .map(|each| syntax_types::kind_bits(Kind::Extra(each)))
    );
    assert_eq!(
        built.parent_of(Position::from(2_u32)),
        Position::from(1_u32)
    );
}

#[test]
fn succeeds() {
    projects_manifest_blocks_only_when_requested();
    check(&super::factory::new(QuietKit));

    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    let word = Kind::Extra(Extra::ModWord);
    out.enter_node(
        syntax_types::kind_bits(Kind::Extra(Extra::ModFile)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    out.token(
        syntax_types::kind_bits(word),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        Offset::from(6_u32),
    );
    out.decoded_token(
        syntax_types::kind_bits(word),
        FieldCode::from(0_u16),
        Offset::from(6_u32),
        Offset::from(12_u32),
        NameText::from("path"),
    );
    out.leave_node(Offset::from(12_u32));
    let built = TreeRead::finished(builder);
    assert_eq!(
        built.decoded_of(Position::from(1_u32)),
        TokenText::AsWritten
    );
    assert_eq!(
        built.decoded_of(Position::from(2_u32)),
        TokenText::Decoded(NameText::from("path"))
    );
}

fn read<S>(service: &S, out: &mut impl TreeRead, source: ByteSlice<'_>)
where
    S: ModfileServicePort,
{
    S::Reader::from((service, out)).read(source);
}

fn projects_manifest_blocks_only_when_requested() {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let service = super::factory::new(QuietKit);
    let input = b"require (\n a v1\n)\n";
    for demand in [TokenDemand::NodesOnly, TokenDemand::WithTokens] {
        let writer = tree.projected_writer(
            Count::from(syntax_types::kinds().count()),
            demand,
            Count::from(input.len()),
        );
        read(&service, writer, ByteSlice::from(input.as_slice()));
        let file = writer.finished();
        let summary = FileSummary::from(file.as_ref());
        assert_eq!(usize::from(summary.nodes), 3);
        if demand == TokenDemand::NodesOnly {
            assert_eq!(summary.nodes, summary.elements);
            assert_eq!(file.token_state(), TokenState::Deferred);
        } else {
            assert_eq!(file.token_state(), TokenState::Materialized);
            let slots = (3..u32::try_from(usize::from(summary.elements)).expect("small module"))
                .map(Position::from)
                .map(|at| {
                    (
                        u32::from(file.parent_of(at)),
                        u32::from(file.ordinal_of(at)),
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(
                slots,
                [
                    (1, 0),
                    (1, 1),
                    (1, 2),
                    (1, 3),
                    (1, 4),
                    (2, 0),
                    (2, 1),
                    (2, 2),
                    (1, 6),
                    (1, 7),
                    (0, 1)
                ]
            );
        }
    }
}
