//! The package's test-only composition with real collaborators and recorder.
use crate::ryo_ql_syntax::service as ryo_ql_syntax;
use crate::{
    CheckEnv, CheckService, ConditionSitesService, ObservationInputsService,
    ProgramIdentityService, ProgramLineService, ProgramTextService, QueryModuleCatalog,
    QueryRequest, QuerySpan, QuerySyntaxService, QueryTokensService, RyoQlSyntaxEnv,
    RyoQlSyntaxService, ValidationService,
};
use instrumentation::{Instruments, Off};
use ryo_operators::OperatorItems;
use ryo_operators::operator_catalog::service::OperatorCatalogService;
use ryo_relations::CatalogService;
use std::marker::PhantomData;

pub(crate) const ROOT: &str =
    "let hits = select * from \"function\"; emit hits subject file key(file);";
pub(crate) const IMPORT: &str =
    "import pick from \"fragment\"; let hits=pick(); emit hits subject file key(file);";
pub(crate) const PARAMETERIZED_FILTER: &str = "param wanted: string; output relation<file:file>; let hits=select file from \"function\" where kind=$wanted; return hits;";
pub(crate) const FRAGMENT: &str = "output relation<file:file>; let hits=select file from \"function\" where kind=\"node\"; return hits;";
pub(crate) struct Environment<I>(PhantomData<I>);
impl<I: Instruments> RyoQlSyntaxEnv for Environment<I> {
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = I;
}
impl<I: Instruments> CheckEnv for Environment<I> {
    type Syntax = RyoQlSyntaxService<Self>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
    type Conditions = ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ObservationInputsService<Self::Instruments>;
    type Validation = ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}
pub(crate) fn checker<I>(kit: I) -> CheckService<Environment<I>>
where
    I: Instruments,
{
    CheckService::new(
        RyoQlSyntaxService::new(grammar(kit.clone()), kit.clone()),
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), kit.clone()),
        ConditionSitesService::new(kit.clone()),
        ObservationInputsService::new(kit.clone()),
        ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(OperatorItems::all(), kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}
pub(crate) fn catalog(modules: &[(&str, &str)]) -> QueryModuleCatalog {
    ryo_ql_syntax::query_module_catalog_try_new(modules.iter().map(|&(id, source)| {
        ryo_ql_syntax::query_module_source_try_new(id.into(), source.into())
            .expect("named fixture module")
    }))
    .expect("distinct fixture module ids")
}
pub(crate) fn request(root: &str, modules: &QueryModuleCatalog) -> QueryRequest {
    QueryRequest {
        text: ryo_ql_syntax::with_modules("<query>".into(), root.into(), modules)
            .expect("named fixture root"),
        observations: vec![],
        hosted: vec![],
        named: vec![],
    }
}
pub(crate) fn span(start: usize, end: usize) -> QuerySpan {
    QuerySpan {
        start: start.into(),
        end: end.into(),
    }
}

pub(crate) fn parser() -> RyoQlSyntaxService<Environment<Off>> {
    RyoQlSyntaxService::new(grammar(Off), Off)
}

/// Compare the full half-open byte span produced by the front end with its independent oracle.
pub(crate) fn check_span(actual: QuerySpan, expected: QuerySpan, case: &str) {
    assert_eq!(actual, expected, "{case}");
}

/// Bind every grammar stage to the recorder used by this fixture.
pub(crate) fn grammar<I>(kit: I) -> <Environment<I> as RyoQlSyntaxEnv>::Documents
where
    I: Instruments,
{
    ProgramTextService::new(
        ProgramLineService::new(
            QuerySyntaxService::new(QueryTokensService::new(kit.clone()), kit.clone()),
            QueryTokensService::new(kit.clone()),
            kit.clone(),
        ),
        ProgramIdentityService::new(kit.clone()),
        kit,
    )
}
