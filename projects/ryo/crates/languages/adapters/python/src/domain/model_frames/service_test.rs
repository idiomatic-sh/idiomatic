//! The `frames` service's cases, on values alone: what a frame holds of a name after bindings, a deletion and a join.
use super::interface::ModelFramesServicePort;
use super::types::{FrameModel, NameAbsence, ParentFrame};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_lexical::types::NamespaceKey;
use crate::domain::model_names::types::NameCode;
use crate::fixtures::contract::QuietKit;
use ryo_language::Position;

/// What the two arms of an alternative do with the one name, after the frame around them bound it.
type Input = (Arm, Arm);
/// How many definitions reach the name after the join, and whether it may be absent.
type Value = Option<(usize, NameAbsence)>;
type Failure = ();

/// What one arm does with the name.
#[derive(Clone, Copy, Debug)]
enum Arm {
    /// Nothing.
    Nothing,
    /// It binds it.
    Binds,
    /// It deletes it.
    Deletes,
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("two_arms_that_bind_leave_both_definitions"),
        word: Word::Succeeds,
        input: || (Arm::Binds, Arm::Binds),
        expect: Expect::Value(Some((2, NameAbsence::Present))),
    },
    Case {
        name: CaseName(
            "an_arm_that_does_nothing_leaves_the_outer_definition_beside_the_other_arms",
        ),
        word: Word::Succeeds,
        input: || (Arm::Nothing, Arm::Binds),
        expect: Expect::Value(Some((2, NameAbsence::Present))),
    },
    Case {
        name: CaseName("an_arm_that_deletes_leaves_the_name_possibly_absent"),
        word: Word::Succeeds,
        input: || (Arm::Deletes, Arm::Binds),
        expect: Expect::Value(Some((1, NameAbsence::Absent))),
    },
    Case {
        name: CaseName("two_arms_that_do_nothing_leave_what_was_there"),
        word: Word::Succeeds,
        input: || (Arm::Nothing, Arm::Nothing),
        expect: Expect::Value(Some((1, NameAbsence::Present))),
    },
];

fn subject(service: &impl ModelFramesServicePort, (first, second): Input) -> Value {
    let frames = service;
    let key = NamespaceKey {
        scope: Position::from(0),
        name: NameCode(0),
    };
    let mut model = FrameModel::default();
    let root = frames.open(&mut model, ParentFrame::Root);
    frames.assign(
        &mut model,
        root,
        key,
        Position::from(1),
        NameAbsence::Present,
    );
    let mut arms = Vec::new();
    for (arm, definition) in [(first, Position::from(2)), (second, Position::from(3))] {
        let frame = frames.open(&mut model, ParentFrame::Within(root));
        match arm {
            Arm::Nothing => {}
            Arm::Binds => {
                frames.assign(&mut model, frame, key, definition, NameAbsence::Present);
            }
            Arm::Deletes => frames.delete(&mut model, frame, key),
        }
        arms.push(frame);
    }
    frames.join(&mut model, root, &arms);
    Option::<super::types::Reaching>::from(frames.lookup(&model, root, key)).map(|found| {
        (
            usize::from(found.end).saturating_sub(usize::from(found.start)),
            found.absence,
        )
    })
}

fn check(service: &impl ModelFramesServicePort) {
    let mut model = FrameModel::default();
    let key = NamespaceKey {
        scope: Position::from(0),
        name: NameCode(0),
    };
    let parent = service.open(&mut model, ParentFrame::Root);
    let value = Position::from(8);
    service.assign(&mut model, parent, key, value, NameAbsence::Present);
    let child = service.open(&mut model, ParentFrame::Within(parent));
    assert_eq!(
        Option::<super::types::Reaching>::from(service.lookup(&model, child, key))
            .map(|found| found.absence),
        Some(NameAbsence::Present)
    );
    service.delete(&mut model, child, key);
    assert_eq!(
        Option::<super::types::Reaching>::from(service.lookup(&model, child, key))
            .map(|found| found.absence),
        Some(NameAbsence::Absent)
    );
    assert_eq!(
        Option::<super::types::Reaching>::from(service.lookup(&model, parent, key))
            .map(|found| found.absence),
        Some(NameAbsence::Present)
    );
}
#[test]
fn succeeds() {
    let service = super::factory::new(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
