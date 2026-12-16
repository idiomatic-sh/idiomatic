//! Every valid split is reported in encounter order with UTF-8 boundaries.
use super::interface::{CaptureWalkServicePort, CaptureWalkSessionServicePort as _};
use super::types::{PathFragment, PatternFragment, SlotRange};
use crate::run::service_test::{Calls, ScanRecorder};
use instrumentation::Off;
use instrumentation::recording::Recorder;
#[test]
fn domain_capture_service_test_succeeds() {
    let events = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "path splits",
        events: events.clone(),
    }));
    assert_eq!(
        &events,
        &Calls(
            "ryo_operators::operator_catalog::concepts::capture_walk::service::walk",
            4
        )
    );
}
fn check<P>(policy: &P)
where
    P: CaptureWalkServicePort<Kit = ScanRecorder>,
{
    assert_eq!(policy.observer().scope, "path splits");
    for (label, pattern, text, expected) in [
        (
            "slots_never_split_utf8_characters",
            "{a}{b}",
            "éab",
            "é,ab|éa,b",
        ),
        (
            "ordinary_slot_does_not_cross_slashes",
            "{a}.rs",
            "a/b.rs",
            "",
        ),
        (
            "crossing_slot_keeps_path_separator",
            "{*a}.rs",
            "a/b.rs",
            "a/b",
        ),
        ("empty_slot_is_not_a_match", "{a}.rs", ".rs", ""),
    ] {
        let mut slots = Vec::new();
        let mut matches = Vec::new();
        P::Walk::from((
            policy,
            PathFragment(text),
            PathFragment("/"),
            &mut slots,
            |ranges: &[SlotRange]| {
                matches.push(
                    ranges
                        .iter()
                        .map(|range| {
                            text.get(range.0.clone())
                                .expect("slot on a character boundary")
                        })
                        .collect::<Vec<_>>()
                        .join(","),
                );
            },
        ))
        .walk(PatternFragment(pattern), 0.into());
        assert_eq!(slots.len(), 0);
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/capture/service_test.rs",
            label,
            &expected,
            &matches.join("|").as_str(),
        );
    }
}

#[test]
fn open_ended_slot_consumes_the_remainder() {
    check_open_end(&super::factory::new(Off));
}
fn check_open_end<P>(policy: &P)
where
    P: CaptureWalkServicePort,
{
    let mut matches = Vec::new();
    P::Walk::from((
        policy,
        PathFragment("éab"),
        PathFragment("/"),
        &mut Vec::new(),
        |ranges: &[SlotRange]| matches.extend(ranges.iter().map(|slot| slot.0.clone())),
    ))
    .walk(PatternFragment("{a"), 0.into());
    assert_eq!(matches.len(), 1);
    assert_eq!(matches.first(), Some(&(0..4)));
}

#[test]
fn an_offset_inside_a_character_leaves_the_next_walk_at_a_valid_boundary() {
    check_offsets(&super::factory::new(Off));
}
fn check_offsets<P>(policy: &P)
where
    P: CaptureWalkServicePort,
{
    let mut slots = Vec::new();
    let mut assignments = Vec::new();
    {
        let mut walk = P::Walk::from((
            policy,
            PathFragment("éab"),
            PathFragment("/"),
            &mut slots,
            |ranges: &[SlotRange]| assignments.push(ranges.to_vec()),
        ));
        walk.walk(PatternFragment("{tail}"), 1.into());
        walk.walk(PatternFragment("{tail}"), 2.into());
    }
    assert_eq!(assignments, [[SlotRange(2..4)]]);
    assert_eq!(slots, Vec::<SlotRange>::new());
}
