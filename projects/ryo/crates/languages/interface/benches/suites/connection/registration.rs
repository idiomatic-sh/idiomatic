//! Verify registered project behavior on each captured inventory before timing the port.

use super::RegistrationReplay;
use crate::connection_fake::{ConnProject, ConnWalk, NAMED_SCHEMA};
use crate::language_capture::LanguageFixture;
use crate::language_capture::check_operation_count;
use crate::project_requests::build_request;
use instrumentation::{Instruments, Off};
use ryo_language::RegisteredWalk as _;
use ryo_language::connection::concepts::language_connection::interface::Connect as _;
use ryo_language::connection::concepts::language_connection::service::LanguageConnectionService;
use ryo_language::connection::concepts::project_delivery::interface::ProjectDelivery as _;
use ryo_language::connection::concepts::project_rows::service::ProjectDeliveryService;
use ryo_language::{
    CatalogService, Connected as _, DictionaryFactory, FilePath, FillService, KindBits,
    LanguageBuild, LanguageName, LanguageSelection as _, Languages, NumberedWalk, ProjectFileRows,
    Relation, Symbols, TextCarriage, WalkVocabulary, link,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Check the single registered reader against the corpus before the full port run.
/// The benchmark provider reads every source and declares no directory exclusions.
pub(super) fn check_project(
    fixture: &LanguageFixture,
    expected: &ProjectFileRows,
) -> Result<(), ReplayError> {
    let walk = NumberedWalk::from_walk(
        ConnWalk(FillService::new(CatalogService, Off)),
        DictionaryFactory::new(Off),
        Off,
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let project = link!(@project ConnProject, Off);
    let connection = LanguageConnectionService::new(Off).connect(
        LanguageName::from("bench-lang".to_owned()),
        LanguageBuild::from("fixture".to_owned()),
        walk,
        project,
    );
    if connection.name().as_ref() != "bench-lang"
        || connection.build().as_ref() != "fixture"
        || !linked_declarations(&connection)
    {
        return Err(ReplayError::new(
            "registered engines differ from the connection fixture",
        ));
    }
    let files: Vec<_> = fixture
        .files
        .iter()
        .map(|file| FilePath::from(file.path.clone()))
        .collect();
    let mut request = build_request(&fixture.manifests, &files);
    request.wanted = vec![Relation::AnalyzedSource];
    let mut batch = ProjectFileRows::new();
    let resolved = connection
        .project()
        .project(&request.as_request(), &mut Symbols::default(), &mut batch)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let languages = Languages(vec![connection]);
    if !languages.skipped().is_empty() {
        return Err(ReplayError::new("connection fixture excluded a directory"));
    }
    let mut delivered = ProjectFileRows::new();
    ProjectDeliveryService::new(Off).deliver(batch, &mut delivered);
    if !resolved.refused.is_empty() || &delivered != expected {
        return Err(ReplayError::new(
            "registered project did not deliver all source IDs in order",
        ));
    }
    Ok(())
}

/// Check the linked contract through the public reader and project interfaces.
pub(super) fn linked_declarations<I>(connection: &ryo_language::LanguageConnection<I>) -> bool
where
    I: Instruments,
{
    let walk = connection.walk();
    let path = ryo_language::SourcePath::from("Cargo.toml");
    walk.vocabulary() == WalkVocabulary::default()
        && usize::from(walk.kind_count()) == 4
        && walk.spells(KindBits::from(1)) == TextCarriage::Carries
        && walk.configuration_identity() == ryo_language::ParseConfigurationIdentity::default()
        && walk.includes_expansions(Relation::TokenLink) == ryo_language::Expansions::Excluded
        && walk.named_declarations() == std::slice::from_ref(&NAMED_SCHEMA)
        && walk.recognizes(path) == ryo_language::Recognition::Reads
        && walk.skips().is_empty()
        && walk.unknown_reasons().is_empty()
        && matches!(walk.source_words(), ryo_language::SourceWords::Undeclared)
        && walk.uses_project() == ryo_language::ProjectUse::Ignores
        && walk
            .capabilities()
            .contains(&ryo_language::OptionalCapability::Identifier)
        && connection.project().primary_role(path) == ryo_language::PrimaryFileRole::Configuration
}

impl ReplayCase<RecordingKit> for RegistrationReplay {
    const OPERATION: OperationId = OperationId::new("language.connection.register");
    type Prepared = Option<crate::connection_fake::Registration>;
    type Expected = String;
    type Output<'a> = Option<ryo_language::LanguageConnection<ComponentKit>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        crate::connection_fake::registration(capture, kit.at_point("language.connection.register"))
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (name, build, walk, project) = state.take()?;
        Some(walk.into_connection(name, build, project))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "registration",
            crate::connection_fake::verify_registration(expected, actual),
        );
    }
}
