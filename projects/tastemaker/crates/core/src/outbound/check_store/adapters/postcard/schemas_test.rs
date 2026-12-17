//! What the postcard schemas read back: the answer they wrote, every text kept once.

use super::StoreSchema;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::check_store::types::Checked;

/// What a row writes.
#[derive(Clone, Copy, Debug)]
enum Written {
    /// An answer that names one rule twice: as a rule that ran, and as a finding's rule.
    OneRuleTwice,
    /// An answer with a repository file and two files from the same package, sharing the package name once.
    SharedPackageFiles,
}

type Input = Written;
/// The texts the store keeps, and whether its answer reads back whole.
type Value = (usize, bool);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_answer_written_is_read_back_each_text_once"),
        word: Word::Succeeds,
        input: || Written::OneRuleTwice,
        expect: Expect::Value((4, true)),
    },
    Case {
        name: CaseName("package_file_locations_intern_the_package_name_once_and_round_trip"),
        word: Word::Succeeds,
        input: || Written::SharedPackageFiles,
        expect: Expect::Value((8, true)),
    },
];

fn subject(written: Input) -> Value {
    use crate::outbound::check_store::types::{
        CheckedFile, CheckedLocation, CheckedPackage, CheckedPath,
    };
    use tastemaker_values::domain::digests::types::Digest;
    use tastemaker_values::domain::files::types::{FileSize, ModifiedTime, Stamp};
    use tastemaker_values::domain::findings::types::{
        Finding, Fingerprint, Help, MessageText, Place, RuleId,
    };
    let answer = match written {
        Written::OneRuleTwice => {
            let rule = tastemaker_values::domain::findings::service::of_rule(RuleId("p/a".into()));
            Checked {
                findings: vec![Finding {
                    path: tastemaker_values::domain::paths::types::RepoPath("src/a.rs".into()),
                    place: Place::Whole,
                    rule: rule.clone(),
                    message: MessageText("a marker".into()),
                    help: Help::Silent,
                    fingerprint: Fingerprint(1),
                }],
                evaluated: [rule].into(),
                ..Checked::default()
            }
        }
        Written::SharedPackageFiles => {
            let stamp = Stamp {
                size: FileSize(10),
                modified: ModifiedTime(20),
            };
            Checked {
                files: vec![
                    CheckedFile {
                        location: CheckedLocation::Repository(CheckedPath("src/a.rs".into())),
                        digest: Digest("d1".into()),
                        stamp,
                    },
                    CheckedFile {
                        location: CheckedLocation::Package {
                            package: CheckedPackage("p".into()),
                            path: CheckedPath("package.toml".into()),
                        },
                        digest: Digest("d2".into()),
                        stamp,
                    },
                    CheckedFile {
                        location: CheckedLocation::Package {
                            package: CheckedPackage("p".into()),
                            path: CheckedPath("rules/a/0.1.0/rule.toml".into()),
                        },
                        digest: Digest("d3".into()),
                        stamp,
                    },
                ],
                ..Checked::default()
            }
        }
    };
    let kept = StoreSchema::with(
        &tastemaker_values::domain::settings::types::Build("b".into()),
        &answer,
    );
    (kept.strings.len(), kept.checked() == Some(answer))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
