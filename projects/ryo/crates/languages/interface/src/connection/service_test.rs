//! Unit tests for `LanguageConnection`.

use super::types::LanguageConnection;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection as language_connection;
use crate::connection::concepts::languages::interface::LanguagesServicePort as _;
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, VisitServicePort,
};
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use crate::connection::concepts::walk_engine::types::OptionalCapabilities;
use crate::connection::concepts::{languages, vocabulary};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::interface::ConnectionServicePort;
use crate::connection::types::FillDemand;
use crate::connection::types::LanguageBuild;
use crate::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use instrumentation::Off;
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::{
    catalog::types::{Expansions, Relation},
    cells::types::FileId,
    description::types::LanguageName,
    terms::types::{AbsenceCause, UnknownName},
};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::TokenDemand;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountingWalk {
    skips: &'static [SkippedDirectory],
    calls: Arc<AtomicUsize>,
}

struct StubReader;

impl NumberedReader for StubReader {
    type Session<'a, C>
        = Self
    where
        C: NumberedConsumer + 'a;
    fn release_tree(&mut self) {}
    fn retained_kinds(&self) -> &[KindBits] {
        &[]
    }
}
impl<C: NumberedConsumer> From<(&mut StubReader, &mut C)> for StubReader {
    fn from(_: (&mut Self, &mut C)) -> Self {
        Self
    }
}
impl VisitServicePort for StubReader {
    fn visit(&mut self, _: VisitRequest<'_>, _: &mut Symbols) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl WalkEngine for CountingWalk {
    type Reader<'a> = StubReader;
    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities(Vec::new())
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("cfg-1")
    }
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        let _previous = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        Count::from(3_usize)
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn open(&self) -> Self::Reader<'_> {
        StubReader
    }
    fn fill_demand(&self, _: Relation) -> FillDemand {
        FillDemand::Unwanted
    }
    fn node_id_demand(&self) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }
    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }
    fn render_support(&self) -> RenderSupport {
        RenderSupport::Unsupported
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        self.skips
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
}

struct StubProject {
    manifests: &'static [ManifestName],
}

impl ProjectEngine for StubProject {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }
    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }
    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _out: crate::connection::concepts::project_rows::types::ProjectOutput<'_>,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        self.manifests
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _out: crate::connection::concepts::project_rows::types::ProjectOutput<'_>,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::empty())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

#[test]
fn a_connection_clones_and_answers_both_engines() {
    static MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"pkg.cfg")];
    let calls = Arc::new(AtomicUsize::new(0_usize));
    let original = registration(
        LanguageName::from("alpha".to_owned()),
        LanguageBuild::from("1.2.3".to_owned()),
        CountingWalk {
            skips: &[],
            calls: Arc::clone(&calls),
        },
        StubProject {
            manifests: MANIFESTS,
        },
    );
    let cloned = original.clone();

    assert_eq!(
        original.as_ref().identity.name.as_ref(),
        "alpha",
        "original name matches"
    );
    assert_eq!(
        cloned.as_ref().identity.name.as_ref(),
        "alpha",
        "cloned name matches"
    );
    assert_eq!(
        original.as_ref().identity.build.as_ref(),
        "1.2.3",
        "original build matches"
    );
    assert_eq!(
        cloned.as_ref().identity.build.as_ref(),
        "1.2.3",
        "cloned build matches"
    );
    assert_eq!(
        usize::from(original.as_ref().walk.kind_count()),
        3_usize,
        "original walk reports kind count"
    );
    assert_eq!(
        usize::from(cloned.as_ref().walk.kind_count()),
        3_usize,
        "cloned walk reports kind count"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2_usize,
        "clone shares the same walk engine instance"
    );
    assert_eq!(
        cloned.as_ref().project.manifest_names(),
        MANIFESTS,
        "cloned project reports manifests"
    );
}

#[test]
fn shared_skip_directory() {
    static SHARED: &[SkippedDirectory] = &[SkippedDirectory::literal(b"vendor")];
    let first = registration(
        LanguageName::from("alpha".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        CountingWalk {
            skips: SHARED,
            calls: Arc::new(AtomicUsize::new(0_usize)),
        },
        StubProject { manifests: &[] },
    );
    let second = registration(
        LanguageName::from("beta".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        CountingWalk {
            skips: SHARED,
            calls: Arc::new(AtomicUsize::new(0_usize)),
        },
        StubProject { manifests: &[] },
    );
    let languages = languages::factory::new(
        Languages(vec![first, second]),
        vocabulary::factory::new(Off),
        Off,
    );
    let skipped = languages.skipped();
    let owners = skipped
        .ranges
        .get(&SkippedDirectory::literal(b"vendor"))
        .map(|&(start, len)| &skipped.owners[start..start + len]);
    let expected_first = LanguageName::from("alpha".to_owned());
    let expected_second = LanguageName::from("beta".to_owned());
    assert_eq!(
        owners,
        Some([&expected_first, &expected_second].as_slice()),
        "shared skip directory preserves both owners in link order"
    );
}

fn registration<W, P>(
    name: LanguageName,
    build: LanguageBuild,
    walk: W,
    project: P,
) -> LanguageConnection<W, P>
where
    W: WalkEngine,
    P: ProjectEngine,
{
    language_connection::factory::new(walk, project, Off).connect(name, build)
}

#[test]
fn registration_preserves_identity() {
    check(language_connection::factory::new(
        CountingWalk {
            skips: &[],
            calls: Arc::default(),
        },
        StubProject { manifests: &[] },
        Off,
    ));
}

fn check(service: impl ConnectionServicePort) {
    let connection = service.connect(
        LanguageName::from("one".to_owned()),
        LanguageBuild::from("two".to_owned()),
    );
    assert_eq!(connection.as_ref().identity.name.as_ref(), "one");
    assert_eq!(connection.as_ref().identity.build.as_ref(), "two");
}
