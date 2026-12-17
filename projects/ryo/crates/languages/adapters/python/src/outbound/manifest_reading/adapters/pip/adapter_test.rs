//! The `pip` adapter of the manifest reading port: the port's contract rows run through it, and the shapes of path it claims.
use super::factory;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract;
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::fixtures::contract::Sample;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim};
use ryo_language::author::types::FilePath;

/// The path of a file.
type Input = &'static str;
/// Whether the adapter claims it.
type Value = Claim;
type Failure = ManifestReadingError;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("requirements_dot_txt_is_claimed_at_any_depth"),
        word: Word::Succeeds,
        input: || "services/api/requirements.txt",
        expect: Expect::Value(Claim::Reads),
    },
    Case {
        name: CaseName("a_requirements_file_with_a_suffix_is_claimed"),
        word: Word::Succeeds,
        input: || "requirements-dev.txt",
        expect: Expect::Value(Claim::Reads),
    },
    Case {
        name: CaseName("a_text_file_in_a_requirements_directory_is_claimed"),
        word: Word::Succeeds,
        input: || "requirements/base.txt",
        expect: Expect::Value(Claim::Reads),
    },
    Case {
        name: CaseName("a_text_file_elsewhere_is_not_claimed"),
        word: Word::Succeeds,
        input: || "docs/notes.txt",
        expect: Expect::Value(Claim::Skips),
    },
    Case {
        name: CaseName("a_non_text_file_in_a_requirements_directory_is_not_claimed"),
        word: Word::Succeeds,
        input: || "requirements/base.in",
        expect: Expect::Value(Claim::Skips),
    },
];

fn subject(path: Input) -> Value {
    factory::new(
        contract::requirement_ports(),
        QuietKit,
        AvailableManifests(Vec::new()),
    )
    .claims(&FilePath::from(String::from(path)))
}

#[test]
fn succeeds() {
    crate::outbound::manifest_reading::fixtures::contract::check(
        |available| {
            factory::new(
                contract::requirement_ports(),
                QuietKit,
                AvailableManifests(available),
            )
        },
        Sample {
            path: "requirements.txt",
            readable: "requests>=2\n",
            broken: "-r missing.txt\n",
            others: &[],
        },
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
