//! Exercise reuse of normal storage and shrinking after an oversized document.
use super::interface::BuffersServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::RustScratch;
use crate::domain::model::types::RustShapeClass;
use crate::domain::spelling::types::{DeclarationState, TypeDeclaration};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use ryo_language::author::concepts::keys::types::KeyBatch;
use ryo_language::{ByteSpan, Instruments};
use ryo_language::{Offset, Position};

use ryo_replay::PointProbe;

type Input = usize;
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("reset_clears_oversized_document"),
    word: Word::Succeeds,
    input: || 32768,
    expect: Expect::Value(0),
}];
fn buffers(kit: impl Instruments) -> impl BuffersServicePort {
    super::factory::new(
        kit,
        RustScratch::default(),
        contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            contracts::columns(QuietKit),
        ),
        crate::domain::model::factory::new(
            QuietKit,
            crate::lib_test::wiring::table(QuietKit),
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        ),
    )
}
fn subject(input: Input) -> Value {
    let mut service = buffers(QuietKit);
    reset(&mut service, input)
}
fn check(service: &mut impl BuffersServicePort) {
    assert_eq!(reset(service, 4), 0);
}
fn reset(service: &mut impl BuffersServicePort, size: usize) -> usize {
    let state = service.state();
    state.symbols.declarations.resize(
        size,
        TypeDeclaration {
            span: ByteSpan::NO_SPAN,
            at: Position::from(1),
        },
    );
    state.model.line_starts.resize(size, Offset::from(1_u32));
    state.symbols.indexed = DeclarationState::Sorted;
    state.model.prepared = Some(KeyBatch::Complete);
    state
        .model
        .classes
        .resize(size, RustShapeClass::Representative(Position::from(1)));
    let mut starts = Vec::<Offset>::with_capacity(state.model.line_starts.capacity());
    starts.shrink_to(8192);
    state.symbols.text.0 = "a".repeat(size * 4);
    // Compare with the allocator's shrink_to result, which can exceed its requested size.
    let mut lines = Vec::<TypeDeclaration>::with_capacity(state.symbols.declarations.capacity());
    lines.shrink_to(1024);
    let mut text = Vec::<u8>::with_capacity(state.symbols.text.0.capacity());
    text.shrink_to(32 * 1024);
    service.reset_after_file();
    let cleared = service.state();
    assert_eq!(cleared.symbols.declarations.len(), 0);
    assert_eq!(cleared.symbols.indexed, DeclarationState::Unbuilt);
    assert_eq!(cleared.model.line_starts.len(), 0);
    assert_eq!(cleared.model.classes.len(), 0);
    assert!(cleared.model.classes.capacity() <= 4096);
    assert!(cleared.model.prepared.is_none());
    assert_eq!(cleared.model.line_starts.capacity(), starts.capacity());
    assert_eq!(cleared.symbols.declarations.capacity(), lines.capacity());
    assert_eq!(cleared.symbols.text.0, "");
    assert_eq!(cleared.symbols.text.0.capacity(), text.capacity());

    cleared.symbols.declarations.len()
}
#[test]
fn succeeds() {
    let name = "ryo_rust::domain::buffers::service::BuffersService.reset_after_file";
    let probe = PointProbe::new(name);
    let mut service = buffers(probe.worker().at_point(name));
    probe
        .verify_once(|| check(&mut service))
        .expect("one measured reset");
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
