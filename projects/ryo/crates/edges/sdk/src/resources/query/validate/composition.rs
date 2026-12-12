//! Once-at-construction composition of [`Validator`] and catalog spelling lookup for
//! `query::operator_word`.

use super::types::{MeasuredValidation, Validator};
use crate::domain::language::types::LanguageRegistrations;
use crate::domain::wiring::types::{SdkCheckEnv, SdkLowerEnv, SdkSyntaxEnv, SharedSyntax};
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::{
    FilePath, LanguageConnection, LanguageError, LanguagePort, LinkedNames, ManifestReading,
    ProjectAnswer, ProjectEntries, ProjectToRead, Symbols, UnknownReasons,
};
use ryo_operators::{
    CompareService, OperatorCatalog as _, OperatorCatalogService, OperatorName, OperatorWord,
};
use ryo_plan::LowerService;
use ryo_plan::lower::service::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{
    CatalogService, DescriptionService, FieldWord, FixedName, KindVocabularies, KindVocabulary,
    KindWord, RowWriter,
};
use ryo_ryoql::{CheckService, SyntaxService};
use ryo_validate::{CheckPort, JudgePort};
use std::sync::Arc;

/// Owned shared [`LanguagePort`] adapter for [`Validator`], capturing the registered language
/// slice once at construction.
#[derive(Clone, Debug)]
struct OwnedLanguagePort(Arc<[LanguageConnection]>);

impl LanguagePort for OwnedLanguagePort {
    fn connections(&self) -> &[LanguageConnection] {
        &self.0
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(
            self.0
                .iter()
                .map(|connection| {
                    let names = connection.walk().vocabulary();
                    KindVocabulary {
                        language: connection.name().clone(),
                        kinds: names
                            .kinds
                            .0
                            .into_iter()
                            .map(|name| KindWord::from(<&str>::from(name).to_owned()))
                            .collect(),
                        fields: names
                            .fields
                            .0
                            .into_iter()
                            .map(|name| FieldWord::from(<&str>::from(name).to_owned()))
                            .collect(),
                        fixed: names
                            .fixed
                            .0
                            .into_iter()
                            .map(|name| FixedName::from(<&str>::from(name).to_owned()))
                            .collect(),
                    }
                })
                .collect(),
        )
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames::default()
    }

    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - LanguagePort contract boundary
        _rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }

    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}

/// Supplied collaborator parts wired by [`compose`].
pub(crate) struct QueryValidateParts<C, J, L, K> {
    /// Front RyoQL checker port.
    pub(crate) check: C,
    /// Plan lowering and typing judge port.
    pub(crate) judge: J,
    /// Linked languages port.
    pub(crate) language: L,
    /// Measuring kit.
    pub(crate) kit: K,
}

/// Wires a validator from its supplied check, judge, language, and measurement parts; it only
/// constructs.
pub(crate) fn compose<C, J, L, K, V, F>(parts: QueryValidateParts<C, J, L, K>, make: F) -> V
where
    C: CheckPort,
    J: JudgePort,
    L: LanguagePort,
    K: Instruments,
    F: FnOnce(C, J, L, K) -> V,
{
    make(parts.check, parts.judge, parts.language, parts.kit)
}

/// Builds a [`Validator`] wired once with silent instrumentation (`InstrumentsOff`).
#[must_use = "invoke validate() on the returned Validator"]
pub(super) fn build_silent_validator<K>(languages: LanguageRegistrations<K>) -> Validator
where
    K: Instruments,
{
    build_validator(languages, InstrumentsOff)
}

/// Builds a [`Validator`] wired once from `languages` and instrumented with `kit`.
#[must_use = "invoke validate() on the returned Validator"]
pub(super) fn build_validator<K, I>(languages: LanguageRegistrations<K>, kit: I) -> Validator
where
    K: Instruments,
    I: Instruments,
{
    let syntax = SharedSyntax(Arc::new(SyntaxService::<SdkSyntaxEnv<I>>::new(kit.clone())));
    let operators = OperatorCatalogService::new(kit.clone());
    let check =
        CheckService::<SdkCheckEnv<I>>::new(syntax, CatalogService, operators.clone(), kit.clone());
    let lower = LowerService::<SdkLowerEnv<I>>::new(LowerParts {
        catalog: CatalogService,
        operators: operators.clone(),
        expand: ryo_plan::ExpansionService::new(CatalogService, operators.clone(), kit.clone()),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(kit.clone()),
            kit.clone(),
        ),
        typing: ryo_plan::TypingService::new(
            CatalogReader::new(CatalogService, kit.clone()),
            DescriptionReader::new(DescriptionService, kit.clone()),
            VocabularyReader::new(kit.clone()),
            kit.clone(),
        ),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    });
    let parts = QueryValidateParts {
        check: ryo_validate::outbound::check::factory::ryoql(check, kit.clone()),
        judge: ryo_validate::outbound::judge::factory::plan(lower, kit.clone()),
        language: OwnedLanguagePort(languages.into_shared()),
        kit: kit.clone(),
    };
    let inner = compose(
        parts,
        ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::<
            ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<_, _, _, I>,
        >::new,
    );
    Validator {
        inner: Box::new(MeasuredValidation {
            inner,
            instruments: kit,
        }),
    }
}

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or format the returned catalog spelling"]
pub(super) fn build_operator_word(name: OperatorName) -> OperatorWord<'static> {
    OperatorCatalogService::new(InstrumentsOff).word(name)
}
