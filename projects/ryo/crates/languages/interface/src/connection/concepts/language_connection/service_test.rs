//! Unit tests for `LanguageConnection`.

use super::interface::{NumberedReader, WalkEngine};
use super::types::LanguageConnection;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::language_connection::interface::Connected as _;
use crate::connection::concepts::language_selection::interface::LanguageSelection as _;
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use ryo_operators::TextCarriage;
use ryo_relations::{
    AbsenceCause, Expansions, FileId, LanguageName, OptionalCapability, Relation, RowWriter,
    UnknownName,
};
use ryo_table::Count;
use ryo_tree::{FileTree, KindBits};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountingWalk {
    skips: &'static [SkippedDirectory],
    calls: Arc<AtomicUsize>,
}

struct StubReader;

impl NumberedReader for StubReader {
    type Instruments = instrumentation::Off;
    fn visit(
        &mut self,
        _visit: VisitRequest<'_>,
        _tree: &mut FileTree<instrumentation::Off>,
        _symbols: &mut Symbols,
        _consume: &mut dyn FnMut(NumberedFile<'_, instrumentation::Off>, &mut Symbols),
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl WalkEngine for CountingWalk {
    type Instruments = instrumentation::Off;
    fn capabilities(&self) -> Vec<OptionalCapability> {
        Vec::new()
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
    fn open(&self) -> Box<dyn NumberedReader<Instruments = Self::Instruments> + '_> {
        Box::new(StubReader)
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
        WalkVocabulary::default()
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
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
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
        _symbols: &mut Symbols,
        _out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

#[test]
fn a_connection_clones_and_answers_both_engines() {
    static MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"pkg.cfg")];
    let calls = Arc::new(AtomicUsize::new(0_usize));
    let original = LanguageConnection::new(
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

    assert_eq!(original.name().as_ref(), "alpha", "original name matches");
    assert_eq!(cloned.name().as_ref(), "alpha", "cloned name matches");
    assert_eq!(original.build().as_ref(), "1.2.3", "original build matches");
    assert_eq!(cloned.build().as_ref(), "1.2.3", "cloned build matches");
    assert_eq!(
        usize::from(original.walk().kind_count()),
        3_usize,
        "original walk reports kind count"
    );
    assert_eq!(
        usize::from(cloned.walk().kind_count()),
        3_usize,
        "cloned walk reports kind count"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2_usize,
        "clone shares the same walk engine instance"
    );
    assert_eq!(
        cloned.project().manifest_names(),
        MANIFESTS,
        "cloned project reports manifests"
    );
}

#[test]
fn shared_skip_directory() {
    static SHARED: &[SkippedDirectory] = &[SkippedDirectory::literal(b"vendor")];
    let first = LanguageConnection::new(
        LanguageName::from("alpha".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        CountingWalk {
            skips: SHARED,
            calls: Arc::new(AtomicUsize::new(0_usize)),
        },
        StubProject { manifests: &[] },
    );
    let second = LanguageConnection::new(
        LanguageName::from("beta".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        CountingWalk {
            skips: SHARED,
            calls: Arc::new(AtomicUsize::new(0_usize)),
        },
        StubProject { manifests: &[] },
    );
    let languages = Languages(vec![first, second]);
    let skipped = languages.skipped();
    let owners = skipped.get(&SkippedDirectory::literal(b"vendor"));
    let expected_first = LanguageName::from("alpha".to_owned());
    let expected_second = LanguageName::from("beta".to_owned());
    assert_eq!(
        owners,
        Some(&vec![&expected_first, &expected_second]),
        "shared skip directory preserves both owners in link order"
    );
}
