//! Confirm token spelling, ownership and requirement order on a real module tree.

use super::interface::ModuleLinesServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::literals::types::Unquoted;
use crate::domain::modfile::interface::ModfileServicePort;
use crate::domain::modfile::interface::{ModuleReadServicePort as _, TreeOutputServicePort};
use crate::domain::modules::types::{ModuleMapping, RequiredLine};
use crate::domain::syntax::types::{self, Kind};
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::Integer;
use ryo_language::MappingKind;
use ryo_language::Position;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_replay::PointProbe;
type Input = &'static [u8];
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("all_require_block_lines_declare_dependencies"),
        word: Word::Succeeds,
        input: || b"require (\n a v1.0.0\n b v1.2.0\n)\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("exclude_is_not_a_requirement"),
        word: Word::Succeeds,
        input: || b"exclude a v1.0.0\n",
        expect: Expect::Value(0),
    },
];
/// Keep the real module parser and its whitespace tokens in every case.
fn parsed(source: ByteSlice<'_>) -> impl TreeRead + use<> {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(types::kinds().count()));
    let out = &mut *builder;
    read(&crate::domain::modfile::factory::new(QuietKit), out, source);
    let built = TreeRead::finished(builder);
    assert_eq!(
        TreeRead::kind_of(built, Position::from(0_u32)),
        types::kind_bits(Kind::Extra(Extra::ModFile))
    );
    table
}
fn subject(source: Input) -> Value {
    let table = parsed(ByteSlice::from(source));
    let tree = crate::fixtures::reading::walked(table.as_ref(), source);
    let service = super::factory::new(QuietKit, crate::domain::literals::factory::new(QuietKit));
    service.requirements(&tree).count()
}
fn check(service: &impl ModuleLinesServicePort) {
    let source = b"require \"example.com/m\" v1.2.3\n".as_slice();
    let table = parsed(ByteSlice::from(source));
    let tree = crate::fixtures::reading::walked(table.as_ref(), source);
    let owner = Position::from(0_u32);
    let path = Position::from(4_u32);
    let text = Unquoted("example.com/m".into());
    let expected = super::types::FoundModuleMapping::Present(ModuleMapping {
        kind: MappingKind::Implicit,
        owner,
    });
    let lines = [RequiredLine {
        path,
        version: Some(Position::from(6_u32)),
        owner,
        ordinal: Integer::from(0_i64),
    }];
    assert_eq!(service.mapping_of(&tree, owner), expected);
    assert_eq!(
        service.mapping_of(&tree, path),
        super::types::FoundModuleMapping::Absent
    );
    assert_eq!(service.word_text(&tree, path), text);
    assert_eq!(service.requirements(&tree).collect::<Vec<_>>(), lines);
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |bytes| Ok(subject(bytes)));
    check(&super::factory::new(
        QuietKit,
        crate::domain::literals::factory::new(QuietKit),
    ));
    each_requirement_closes_its_clock_before_returning_to_the_consumer();
}

/// The iterator stays alive across the assertions so a span tied to its lifetime fails.
fn each_requirement_closes_its_clock_before_returning_to_the_consumer() {
    let source = b"require example.com/a v1.2.3\nexclude example.com/b v1.0.0\n".as_slice();
    let table = parsed(ByteSlice::from(source));
    let tree = crate::fixtures::reading::walked(table.as_ref(), source);
    let probe =
        PointProbe::new("ryo_go::domain::module_lines::service::ModuleLinesService.requirements");
    let service = super::factory::new(
        probe.worker(),
        crate::domain::literals::factory::new(probe.worker()),
    );
    let mut requirements = service.requirements(&tree);
    let line = probe
        .verify_once(|| requirements.next())
        .expect("balanced first pull")
        .expect("one required module");
    assert_eq!(
        service.word_text(&tree, line.path),
        Unquoted("example.com/a".into())
    );
    assert_eq!(
        probe
            .verify_once(|| {
                let end = requirements.next();
                assert_eq!(requirements.next(), None);
                end
            })
            .expect("balanced exhaustion"),
        None
    );
}

fn read<S>(service: &S, out: &mut impl TreeOutputServicePort, source: ByteSlice<'_>)
where
    S: ModfileServicePort,
{
    S::Reader::from((service, out)).read(source);
}
