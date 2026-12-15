//! Bind caller-selected workflows and assemble the registered SDK query services.

use crate::domain::wiring::types::{SdkCheckEnv, SdkSyntaxEnv, SharedSyntax};
use crate::query::{InstrumentsOff, LanguageRegistrations, Validator};
use crate::resources::query::validate::composition;
use crate::resources::query::validate::interface::ValidateEntryServicePort;
use instrumentation::Instruments;
use ryo_language::{LanguagePortService, Languages};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_relations::CatalogService;
use ryo_ryoql::{CheckEnv, CheckService, RyoQlSyntaxEnv, RyoQlSyntaxService};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use std::sync::Arc;

/// Build a reusable validation entry. Each request passes the SDK schema before
/// the supplied recorder measures dispatch to the selected workflow.
///
/// Implement [`ValidateUseCase`] from `idiomatic-sh-ryo-validate` and [`Instruments`]
/// from `idiomatic-instrumentation` using versions compatible with the SDK.
/// Import [`crate::query::ValidateEntryServicePort`] to call `validate`.
#[must_use = "call validate on the returned entry"]
pub fn new(
    workflow: impl ValidateUseCase,
    instruments: impl Instruments,
) -> impl ValidateEntryServicePort {
    composition::build(workflow, instruments)
}

impl Validator<()> {
    /// Builds and wires a validator once over `languages` with silent instrumentation.
    ///
    /// Functions borrowing this handle can accept `&Validator<impl ValidateEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn new(
        languages: LanguageRegistrations<
            InstrumentsOff,
            impl ryo_language::Dictionaries<Instruments = InstrumentsOff>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
    ) -> Validator<impl ValidateEntryServicePort> {
        Self::instrumented(languages)
    }

    /// Builds and wires a validator once over `languages` while recording instrumentation points
    /// on the registration bundle's kit.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn instrumented<I>(
        languages: LanguageRegistrations<
            I,
            impl ryo_language::Dictionaries<Instruments = I>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
    ) -> Validator<impl ValidateEntryServicePort>
    where
        I: Instruments,
    {
        let kit = languages.kit;
        let syntax = SharedSyntax(Arc::new(syntax(kit.clone())));
        let operators = operator_catalog(kit.clone());
        let check = checker(syntax, &operators, kit.clone());
        let compare = CompareService::new(ryo_operators::FunctionItems::all(), kit.clone());
        let lower = lowering(&operators, compare, kit.clone());
        let workflow = ryo_validate::factory::new(
            check,
            lower,
            LanguagePortService::new(Languages(languages.connections), kit.clone()),
            kit.clone(),
        );
        Validator {
            inner: new(workflow, kit),
        }
    }
}

impl<I: Instruments> RyoQlSyntaxEnv for SdkSyntaxEnv<I> {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = I;
}

impl<I: Instruments> CheckEnv for SdkCheckEnv<I> {
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
    type Syntax = SharedSyntax<RyoQlSyntaxService<SdkSyntaxEnv<I>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Bind the SDK's RyoQL document reader to its recorder.
pub(crate) fn syntax<I>(kit: I) -> RyoQlSyntaxService<SdkSyntaxEnv<I>>
where
    I: Instruments,
{
    RyoQlSyntaxService::<SdkSyntaxEnv<I>>::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(
                    ryo_ryoql::QueryTokensService::new(kit.clone()),
                    kit.clone(),
                ),
                ryo_ryoql::QueryTokensService::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::ProgramIdentityService::new(kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}

/// Static merge session binding plan lowering collaborators and kit `K`.
#[derive(Debug)]
struct MergeSessionsService<K> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<K>,
    /// Recorder for merge and normalization.
    instruments: K,
}

impl<K: Instruments> ryo_plan::lower::interface::MergeSessionsServicePort
    for MergeSessionsService<K>
{
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Resolve operator names from the same catalog used for checking and lowering.
pub(crate) fn operator_catalog<I>(kit: I) -> OperatorCatalogService<I>
where
    I: Instruments,
{
    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit)
}

/// Wire checking to the selected document reader and operator catalog.
pub(crate) fn checker<I>(
    syntax: SharedSyntax<RyoQlSyntaxService<SdkSyntaxEnv<I>>>,
    operators: &OperatorCatalogService<I>,
    kit: I,
) -> CheckService<SdkCheckEnv<I>>
where
    I: Instruments,
{
    CheckService::<SdkCheckEnv<I>>::new(
        syntax,
        CatalogService,
        operators.clone(),
        ryo_ryoql::ConditionSitesService::new(kit.clone()),
        ryo_ryoql::ObservationInputsService::new(kit.clone()),
        ryo_ryoql::ValidationService::new(CatalogService, operators.clone(), kit.clone()),
        kit,
    )
}

/// Bind lowering once to the query's operators, comparisons and recorder.
pub(crate) fn lowering<I>(
    operators: &OperatorCatalogService<I>,
    compare: CompareService<I>,
    kit: I,
) -> impl ryo_plan::lower::interface::LowerServicePort + use<I>
where
    I: Instruments,
{
    ryo_plan::factory::new(LowerParts {
        sessions: MergeSessionsService {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: kit.clone(),
        },
        expand: {
            let arguments = ryo_plan::ArgumentsService::new(kit.clone());
            let parsers = ryo_plan::ParsersService::new(arguments.clone(), kit.clone());
            let text =
                ryo_plan::TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
            let calls =
                ryo_plan::OperatorsService::new(arguments.clone(), parsers, text, kit.clone());
            ryo_plan::ExpansionService::new(
                CatalogService,
                operators.clone(),
                arguments,
                calls,
                kit.clone(),
            )
        },
        kind_check: ryo_plan::KindCheckService::new(CatalogService, compare, kit.clone()),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(kit.clone()),
            ryo_plan::factory::new(kit.clone()).sessions(),
        ))
        .typing(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit,
    })
    .lower()
}
use crate::query::{Cache, CacheEntryServicePort};
use crate::resources::query::cache::{
    composition as cache_composition, connections as cache_connections,
    types::{CacheInputs, CachePoint, CacheSettingsSchema},
};
use ryo_query::outbound::cache::{
    factory as stores,
    types::{CacheBuild, CacheLocation},
};
use std::path::PathBuf;

impl Cache<()> {
    /// Returns a store that keeps nothing between rounds; suitable for single-call processes.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn off() -> Cache<impl CacheEntryServicePort> {
        Self::off_with(instrumentation::Off)
    }

    /// Returns a discard store reporting its cache operations on the caller's kit.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn off_with<I>(kit: I) -> Cache<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Cache {
            entry: cache_composition::build(stores::discard(kit)),
            inputs: CacheInputs::InProcess,
        }
    }

    /// Returns an in-process store that reuses findings across repeated rounds on one `Linter`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn memory() -> Cache<impl CacheEntryServicePort> {
        Self::memory_with(instrumentation::Off)
    }

    /// Returns an in-process findings store instrumented with `kit`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn memory_with<I>(kit: I) -> Cache<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        kit.clone().measure(CachePoint::Memory.into(), || Cache {
            entry: cache_composition::build(stores::memory(kit)),
            inputs: CacheInputs::InProcess,
        })
    }

    /// Returns a persistent store at `directory` scoped to the running binary's build identity.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn at(directory: PathBuf) -> Cache<impl CacheEntryServicePort> {
        Self::at_with(directory, instrumentation::Off)
    }

    /// Returns a persistent store at `directory` instrumented with `kit`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn at_with<I>(directory: PathBuf, kit: I) -> Cache<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Self::at_with_build(directory, CacheBuild::Running, kit)
    }

    /// Resolve the build and directory once for both findings and pack storage.
    pub(crate) fn at_with_build(
        directory: PathBuf,
        build: CacheBuild,
        kit: impl Instruments,
    ) -> Cache<impl CacheEntryServicePort> {
        let connections = cache_connections::connect();
        let location = CacheLocation::from(CacheSettingsSchema { directory, build });
        Cache {
            entry: cache_composition::build(stores::file(location.clone(), kit)),
            inputs: CacheInputs::Disk {
                connections,
                location,
            },
        }
    }
}
