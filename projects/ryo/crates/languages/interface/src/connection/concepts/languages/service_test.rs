//! Unit tests for `Languages::reads` and `Languages::skipped`.
use super::types::Languages;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection as language_connection;
use crate::connection::concepts::language_port::factory as port_factory;
use crate::connection::concepts::language_port::interface::LanguagePortServicePort as _;
use crate::connection::concepts::languages::interface::LanguagesServicePort;
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, VisitServicePort,
};
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use crate::connection::concepts::walk_engine::types::OptionalCapabilities;
use crate::connection::concepts::{project_rows, vocabulary};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::interface::ConnectionServicePort as _;
use crate::connection::types::FillDemand;
use crate::connection::types::LanguageBuild;
use crate::connection::types::LanguageConnection;
use crate::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use instrumentation::Off;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::TokenDemand;

struct ExtWalk {
    extension: &'static str,
    skips: &'static [SkippedDirectory],
}

struct EmptyReader;

impl NumberedReader for EmptyReader {
    type Session<'a, C>
        = Self
    where
        C: NumberedConsumer + 'a;
    fn release_tree(&mut self) {}
    fn retained_kinds(&self) -> &[KindBits] {
        &[]
    }
}
impl<C: NumberedConsumer> From<(&mut EmptyReader, &mut C)> for EmptyReader {
    fn from(_: (&mut Self, &mut C)) -> Self {
        Self
    }
}
impl VisitServicePort for EmptyReader {
    fn visit(&mut self, _: VisitRequest<'_>, _: &mut Symbols) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl WalkEngine for ExtWalk {
    type Reader<'a> = EmptyReader;
    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities(Vec::new())
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn open(&self) -> Self::Reader<'_> {
        EmptyReader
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
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref().ends_with(self.extension) {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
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
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(vec![NameText::from(self.extension)]),
            ..WalkVocabulary::empty()
        }
    }
}

struct EmptyProject;

impl ProjectEngine for EmptyProject {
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
        _out: project_rows::types::ProjectOutput<'_>,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _out: project_rows::types::ProjectOutput<'_>,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::empty())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

#[test]
fn reads_and_skipped_over_linked_languages() {
    static FIRST_SKIPS: &[SkippedDirectory] = &[
        SkippedDirectory::literal(b"build"),
        SkippedDirectory::literal(b"cache"),
    ];
    static SECOND_SKIPS: &[SkippedDirectory] = &[
        SkippedDirectory::literal(b"cache"),
        SkippedDirectory::literal(b"dist"),
    ];
    let first = registration(
        LanguageName::from("first".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        ExtWalk {
            extension: ".foo",
            skips: FIRST_SKIPS,
        },
        EmptyProject,
    );
    let second = registration(
        LanguageName::from("second".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        ExtWalk {
            extension: ".bar",
            skips: SECOND_SKIPS,
        },
        EmptyProject,
    );
    let languages = super::factory::new(
        Languages(vec![first, second]),
        vocabulary::factory::new(Off),
        Off,
    );
    check(&languages);

    assert_eq!(
        languages.reads(SourcePath::from("src/a.foo")),
        Recognition::Reads,
        "first language recognizes .foo"
    );
    assert_eq!(
        languages.reads(SourcePath::from("src/b.bar")),
        Recognition::Reads,
        "second language recognizes .bar"
    );
    assert_eq!(
        languages.reads(SourcePath::from("src/c.baz")),
        Recognition::Declines,
        "unknown extension is declined"
    );

    let skipped = languages.skipped();
    let keys: Vec<&'static str> = skipped.ranges.keys().copied().map(Into::into).collect();
    assert_eq!(
        keys,
        vec!["build", "cache", "dist"],
        "skipped directories are sorted by directory name"
    );
    let name_first = LanguageName::from("first".to_owned());
    let name_second = LanguageName::from("second".to_owned());
    let cache_owners = skipped
        .ranges
        .get(&SkippedDirectory::literal(b"cache"))
        .map(|&(start, len)| &skipped.owners[start..start + len]);
    assert_eq!(
        cache_owners,
        Some([&name_first, &name_second].as_slice()),
        "shared skipped directory lists both languages in link order"
    );

    let port = port_factory::new(languages, project_rows::factory::new(Off), Off);
    let actual = port.kind_vocabularies();
    let [foo, bar] = actual.0.as_slice() else {
        panic!("expected two linked grammars")
    };
    assert_eq!(foo.language, name_first);
    assert_eq!(bar.language, name_second);
    assert_eq!(
        foo.kinds,
        [ryo_relations::description::types::KindWord::from(
            ".foo".to_owned()
        )]
    );
    assert_eq!(
        bar.kinds,
        [ryo_relations::description::types::KindWord::from(
            ".bar".to_owned()
        )]
    );
    let port_ref = &port;
    assert_eq!(
        port_ref.connections().len(),
        2_usize,
        "reference adapter forwards LanguagePort"
    );
}

#[test]
fn default_languages_have_no_providers() {
    let languages = Languages::<ExtWalk, EmptyProject>::empty();
    assert!(languages.0.is_empty());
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

fn check(service: &impl LanguagesServicePort) {
    assert_eq!(service.connections().len(), 2);
    assert_eq!(service.collect().0.len(), 2);
}
