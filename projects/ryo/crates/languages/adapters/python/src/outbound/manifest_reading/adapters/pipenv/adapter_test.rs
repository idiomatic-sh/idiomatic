//! The `pipenv` adapter of the manifest reading port: the port's contract rows run through it, and the paths it claims.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract;
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::factory;
use crate::outbound::manifest_reading::fixtures::contract::{Sample, check};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::Claim;
use ryo_language::FilePath;

/// The path of a file.
type Input = &'static str;
/// Whether the adapter claims it.
type Value = Claim;
type Failure = ManifestReadingError;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_pipfile_is_claimed_at_any_depth"),
        word: Word::Succeeds,
        input: || "apps/web/Pipfile",
        expect: Expect::Value(Claim::Reads),
    },
    Case {
        name: CaseName("a_lock_file_is_not_claimed"),
        word: Word::Succeeds,
        input: || "Pipfile.lock",
        expect: Expect::Value(Claim::Skips),
    },
];

fn subject(path: Input) -> Value {
    factory::pipenv(
        contract::packages(),
        contract::dependencies(),
        contract::QuietKit,
    )
    .claims(&FilePath::from(String::from(path)))
}

#[test]
fn succeeds() {
    check(
        |_| {
            factory::pipenv(
                contract::packages(),
                contract::dependencies(),
                contract::QuietKit,
            )
        },
        Sample {
            path: "app/Pipfile",
            readable: "[packages]\nrequests = \"*\"\n",
            broken: "[packages\nrequests = ",
            others: &[],
        },
    );
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
