//! The package's test-only composition with real collaborators and recorder.
use crate::syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use crate::{
    CheckEnv, CheckService, DocumentSyntaxEnv, DocumentSyntaxService, QueryModuleCatalog,
    QueryRequest, QuerySpan,
};
use instrumentation::Instruments;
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
impl<I: Instruments> DocumentSyntaxEnv for Environment<I> {
    type Documents = crate::ProgramTextService<
        crate::ProgramLineService<
            crate::QuerySyntaxService<
                crate::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            crate::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        crate::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = I;
}
impl<I: Instruments> CheckEnv for Environment<I> {
    type Syntax = DocumentSyntaxService<Self>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
    type Conditions = crate::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = crate::ObservationInputsService<Self::Instruments>;
    type Validation = crate::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}
pub(crate) fn checker<I>(kit: I) -> CheckService<Environment<I>>
where
    I: Instruments,
{
    CheckService::new(
        DocumentSyntaxService::new(grammar(kit.clone()), kit.clone()),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone()),
        crate::ConditionSitesService::new(kit.clone()),
        crate::ObservationInputsService::new(kit.clone()),
        crate::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}
pub(crate) fn catalog(modules: &[(&str, &str)]) -> QueryModuleCatalog {
    query_module_catalog_try_new(modules.iter().map(|&(id, source)| {
        query_module_source_try_new(id.into(), source.into()).expect("named fixture module")
    }))
    .expect("distinct fixture module ids")
}
pub(crate) fn request(root: &str, modules: &QueryModuleCatalog) -> QueryRequest {
    QueryRequest {
        text: with_modules("<query>".into(), root.into(), modules).expect("named fixture root"),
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

pub(crate) fn parser() -> DocumentSyntaxService<Environment<instrumentation::Off>> {
    DocumentSyntaxService::new(grammar(instrumentation::Off), instrumentation::Off)
}

/// Compare the full half-open byte span produced by the front end with its independent oracle.
pub(crate) fn check_span(actual: QuerySpan, expected: QuerySpan, case: &str) {
    assert_eq!(actual, expected, "{case}");
}

/// Bind every grammar stage to the recorder used by this fixture.
pub(crate) fn grammar<I>(kit: I) -> <Environment<I> as DocumentSyntaxEnv>::Documents
where
    I: Instruments,
{
    crate::ProgramTextService::new(
        crate::ProgramLineService::new(
            crate::QuerySyntaxService::new(
                crate::QueryTokensService::new(kit.clone()),
                kit.clone(),
            ),
            crate::QueryTokensService::new(kit.clone()),
            kit.clone(),
        ),
        crate::ProgramIdentityService::new(kit.clone()),
        kit,
    )
}
