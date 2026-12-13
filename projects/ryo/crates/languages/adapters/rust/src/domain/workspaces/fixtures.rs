//! The test support of the `workspaces` concept: a repository held in memory that answers what a pass of the domain wants, and a
//! pass run again until it wants nothing.

use crate::domain::paths::interface::Paths as _;
use crate::domain::paths::service::PathsService;
use crate::domain::paths::types::Settlement;
use crate::domain::workspaces::interface::Workspaces as _;

use crate::domain::workspaces::types::{Looking, Reason};
use crate::outbound::conditions::factory::cargo_platform;
use crate::outbound::conditions::interface::ConditionsOutboundPort as _;
use crate::outbound::manifest::factory::toml;
use crate::outbound::manifest::interface::ManifestOutboundPort as _;
use crate::outbound::pattern_matching::factory::globset;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort as _;
use crate::outbound::repository::fixtures::fake::RepositoryFake;
use crate::outbound::repository::interface::RepositoryOutboundPort as _;

/// The files of a repository: path and text.
pub(crate) type Files = &'static [(&'static str, &'static str)];

/// The result of `pass` over `files`, run until it wants nothing the repository can tell.
pub(crate) fn answering<T>(files: Files, mut pass: impl FnMut(&mut Looking) -> T) -> T {
    let fake = RepositoryFake {
        files: files
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect(),
    };
    let mut looking = Looking::default();
    loop {
        let result = pass(&mut looking);
        if crate::workspaces(crate::fixtures::contract::QuietKit).settled(&looking)
            == Settlement::Settled
        {
            return result;
        }
        for path in std::mem::take(&mut looking.manifests.wanted) {
            let told = PathsService::new(crate::fixtures::contract::QuietKit)
                .present(fake.text(&path))
                .ok_or_else(|| Reason(path.0.clone()))
                .and_then(|text| {
                    toml(crate::fixtures::contract::QuietKit)
                        .read(&text)
                        .map_err(|error| Reason(error.to_string().into()))
                });
            let _prev = looking.manifests.seen.insert(path, told);
        }
        looking.directories.seen.extend(
            std::mem::take(&mut looking.directories.wanted)
                .into_iter()
                .map(|directory| {
                    let entries = fake.entries(&directory).0;
                    (directory, entries)
                }),
        );
        looking
            .matches
            .seen
            .extend(
                std::mem::take(&mut looking.matches.wanted)
                    .into_iter()
                    .map(|comparison| {
                        let matching = globset(crate::fixtures::contract::QuietKit)
                            .matches(&comparison.pattern, &comparison.name)
                            .map_err(|err| Reason(err.to_string().into()));
                        (comparison, matching)
                    }),
            );
        looking.configurations.seen.extend(
            std::mem::take(&mut looking.configurations.wanted)
                .into_iter()
                .map(|directory| (directory, Vec::new())),
        );
        looking.platforms.seen.extend(
            std::mem::take(&mut looking.platforms.wanted)
                .into_iter()
                .map(|platform| {
                    let shown = cargo_platform(crate::fixtures::contract::QuietKit).show(&platform);
                    (platform, shown)
                }),
        );
    }
}

/// Workspace with a member that brings in a second member via a path dependency.
pub(crate) const PATH_MEMBER: Files = &[
    ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
    (
        "app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n[dependencies]\nhelper = { path = \"../helper\", optional = true }\n[target.'cfg( all( unix, target_pointer_width = \"64\" ) )'.dev-dependencies]\nhelper = { path = \"../helper\" }\n",
    ),
    ("app/src/lib.rs", ""),
    (
        "helper/Cargo.toml",
        "[package]\nname = \"helper\"\nversion = \"0.1.0\"\n",
    ),
    ("helper/src/lib.rs", ""),
];
