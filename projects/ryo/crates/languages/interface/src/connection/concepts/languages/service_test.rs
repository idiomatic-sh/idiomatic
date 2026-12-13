//! Unit tests for `Languages::reads` and `Languages::skipped`.

use super::interface::LinkedVocabularies as _;
use super::service::LanguagesService;
use super::types::Languages;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::language_connection::interface::{NumberedReader, WalkEngine};
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::language_port::interface::LanguagePort as _;
use crate::connection::concepts::language_selection::interface::LanguageSelection as _;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::interface::VocabularyExport;
use crate::connection::concepts::vocabulary::types::{
    LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use instrumentation::Off;
use ryo_operators::TextCarriage;
use ryo_relations::{
    AbsenceCause, Expansions, FileId, LanguageName, OptionalCapability, Relation, RowWriter,
    UnknownName,
};
use ryo_table::Count;
use ryo_tree::{FileTree, KindBits};

struct RenamedKinds;

impl VocabularyExport for RenamedKinds {
    fn project(
        &self,
        language: &LanguageName,
        _names: WalkVocabulary,
    ) -> ryo_relations::KindVocabulary {
        ryo_relations::KindVocabulary {
            language: language.clone(),
            kinds: vec![ryo_relations::KindWord::from("selected".to_owned())],
            fields: vec![],
            fixed: vec![],
        }
    }
}

struct ExtWalk {
    extension: &'static str,
    skips: &'static [SkippedDirectory],
}

struct EmptyReader;

impl NumberedReader for EmptyReader {
    type Instruments = Off;
    fn visit(
        &mut self,
        _visit: VisitRequest<'_>,
        _tree: &mut FileTree<Off>,
        _symbols: &mut Symbols,
        _consume: &mut dyn FnMut(NumberedFile<'_, Off>, &mut Symbols),
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl WalkEngine for ExtWalk {
    type Instruments = Off;
    fn capabilities(&self) -> Vec<OptionalCapability> {
        Vec::new()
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
    fn open(&self) -> Box<dyn NumberedReader<Instruments = Self::Instruments> + '_> {
        Box::new(EmptyReader)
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
            kinds: crate::connection::concepts::vocabulary::types::WalkKinds(vec![
                ryo_table::NameText::from(self.extension),
            ]),
            ..WalkVocabulary::default()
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
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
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
        _symbols: &mut Symbols,
        _out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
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
    let first = LanguageConnection::new(
        LanguageName::from("first".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        ExtWalk {
            extension: ".foo",
            skips: FIRST_SKIPS,
        },
        EmptyProject,
    );
    let second = LanguageConnection::new(
        LanguageName::from("second".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        ExtWalk {
            extension: ".bar",
            skips: SECOND_SKIPS,
        },
        EmptyProject,
    );
    let languages = Languages(vec![first, second]);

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
    let keys: Vec<&'static str> = skipped.keys().copied().map(Into::into).collect();
    assert_eq!(
        keys,
        vec!["build", "cache", "dist"],
        "skipped directories are sorted by directory name"
    );
    let name_first = LanguageName::from("first".to_owned());
    let name_second = LanguageName::from("second".to_owned());
    assert_eq!(
        skipped.get(&SkippedDirectory::literal(b"cache")),
        Some(&vec![&name_first, &name_second]),
        "shared skipped directory lists both languages in link order"
    );

    let projected = LanguagesService::new(RenamedKinds, Off).collect(&languages);
    let [projected_first, projected_second] = projected.0.as_slice() else {
        panic!("expected two projected grammars")
    };
    assert_eq!(projected_first.language, name_first);
    assert_eq!(projected_second.language, name_second);
    assert_eq!(
        projected_first.kinds,
        [ryo_relations::KindWord::from("selected".to_owned())]
    );
    assert_eq!(projected_first.kinds, projected_second.kinds);

    let port = crate::language_port(languages, Off);
    let actual = port.kind_vocabularies();
    let [foo, bar] = actual.0.as_slice() else {
        panic!("expected two linked grammars")
    };
    assert_eq!(foo.language, name_first);
    assert_eq!(bar.language, name_second);
    assert_eq!(
        foo.kinds,
        [ryo_relations::KindWord::from(".foo".to_owned())]
    );
    assert_eq!(
        bar.kinds,
        [ryo_relations::KindWord::from(".bar".to_owned())]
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
    let languages = Languages::<Off>::default();
    assert!(languages.0.is_empty());
}
