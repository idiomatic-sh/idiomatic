//! The `native` adapter of the repository port: the port's contract rows run through it, over files written for the purpose, then the
//! cases specific to it.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::paths::interface::PathsServicePort as _;
use crate::domain::paths::types::{Height, Placement, RepoPath, SectionPresence};
use crate::domain::rust_targets::types::WrittenPath;
use crate::fixtures::contract::QuietKit;
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::fixtures::contract::FILES;
use crate::outbound::repository::interface::RepositoryOutboundPort as _;
use ryo_language::author::types::RootPath;
use ryo_replay::PointProbe;
use tempfile::TempDir;

/// What a row of the cases asks of the files.
#[derive(Clone, Copy)]
enum Scenario {
    /// The text of a file that is not text.
    Binary,
    /// The text of a file that is not there.
    Missing,
    /// What a directory that is not there holds.
    NoDirectory,
    /// `target-dir = "../target"` placed from the repository root resolves outside the repository.
    PlacedParentOutside,
    /// `target-dir = "sub/./out"` placed from the repository root resolves cleanly inside.
    PlacedNormalizedInside,
}

/// What a row of the cases asks.
type Input = Scenario;
/// What came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// The text of a file, when it has one.
    Text(Option<&'static str>),
    /// The names of what a directory holds.
    Entries(&'static [&'static str]),
    /// Placement relative to the repository root.
    Placed(Option<&'static str>),
}
type Value = Answer;
type Failure = RepositoryError;

/// A directory holding the contract's files and a file that is not text.
fn written() -> TempDir {
    let root = tempfile::tempdir().expect("a directory");
    for (path, text) in FILES {
        let place = root.path().join(path);
        std::fs::create_dir_all(place.parent().expect("a parent")).expect("a directory");
        std::fs::write(place, text).expect("a file");
    }
    std::fs::write(root.path().join("binary"), [0xff_u8, 0xfe]).expect("a file");
    root
}

fn subject(scenario: Input) -> Value {
    let root = written();
    let adapter = super::factory::new(
        QuietKit,
        RootPath::from(root.path().to_string_lossy().into_owned()),
    );
    match scenario {
        Scenario::Binary => Answer::Text(
            match crate::domain::paths::factory::new(QuietKit)
                .present(adapter.text(&RepoPath("binary".into())))
            {
                SectionPresence::Present(text) => Some(&*Box::leak(text.0)),
                SectionPresence::Absent => None,
            },
        ),
        Scenario::Missing => Answer::Text(
            match crate::domain::paths::factory::new(QuietKit)
                .present(adapter.text(&RepoPath("missing".into())))
            {
                SectionPresence::Present(text) => Some(&*Box::leak(text.0)),
                SectionPresence::Absent => None,
            },
        ),
        Scenario::NoDirectory => {
            let listed: Vec<&'static str> = adapter
                .entries(&RepoPath("missing".into()))
                .0
                .into_iter()
                .map(|entry| &*Box::leak(entry.name.0))
                .collect();
            Answer::Entries(Box::leak(listed.into_boxed_slice()))
        }
        Scenario::PlacedParentOutside => match adapter.placed(
            &RepoPath(Box::default()),
            Height(0),
            &WrittenPath("../target".into()),
        ) {
            Placement::Outside => Answer::Placed(None),
            Placement::Inside(path) => Answer::Placed(Some(Box::leak(path.0))),
        },
        Scenario::PlacedNormalizedInside => match adapter.placed(
            &RepoPath(Box::default()),
            Height(0),
            &WrittenPath("sub/./out".into()),
        ) {
            Placement::Outside => Answer::Placed(None),
            Placement::Inside(path) => Answer::Placed(Some(Box::leak(path.0))),
        },
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_file_that_is_not_text_has_no_text"),
        word: Word::Succeeds,
        input: || Scenario::Binary,
        expect: Expect::Value(Answer::Text(None)),
    },
    Case {
        name: CaseName("a_file_that_is_not_there_has_no_text"),
        word: Word::Succeeds,
        input: || Scenario::Missing,
        expect: Expect::Value(Answer::Text(None)),
    },
    Case {
        name: CaseName("a_directory_that_is_not_there_holds_nothing"),
        word: Word::Succeeds,
        input: || Scenario::NoDirectory,
        expect: Expect::Value(Answer::Entries(&[])),
    },
    Case {
        name: CaseName("target_dir_climbing_above_root_is_placed_outside"),
        word: Word::Succeeds,
        input: || Scenario::PlacedParentOutside,
        expect: Expect::Value(Answer::Placed(None)),
    },
    Case {
        name: CaseName("target_dir_with_dot_segments_normalizes_inside"),
        word: Word::Succeeds,
        input: || Scenario::PlacedNormalizedInside,
        expect: Expect::Value(Answer::Placed(Some("sub/out"))),
    },
];

#[test]
fn succeeds() {
    let root = written();
    crate::outbound::repository::fixtures::contract::check(&super::factory::new(
        QuietKit,
        RootPath::from(root.path().to_string_lossy().into_owned()),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    let wiring = [Case {
        name: CaseName("factory_uses_the_callers_recorder"),
        word: Word::Succeeds,
        input: || {
            PointProbe::new(
                "ryo_rust::outbound::repository::adapters::native::adapter::RepositoryNativeAdapter.text",
            )
        },
        expect: Expect::Value("app".into()),
    }];
    cases::run(&wiring, Word::Succeeds, |input| {
        Ok::<_, ()>(factory_uses_the_callers_recorder(&input))
    });
}

fn factory_uses_the_callers_recorder(point: &PointProbe) -> Box<str> {
    let root = written();
    let adapter = super::factory::new(
        point.worker(),
        RootPath::from(root.path().join("app").to_string_lossy().into_owned()),
    );
    let answer = point
        .verify_once(|| adapter.text(&RepoPath("marker".into())))
        .expect("one measured text");
    let SectionPresence::Present(text) =
        crate::domain::paths::factory::new(QuietKit).present(answer)
    else {
        panic!("marker in selected root");
    };
    text.0
}
