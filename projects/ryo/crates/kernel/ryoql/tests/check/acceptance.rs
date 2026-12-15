//! Bind the original Gherkin examples to the public parser and checker.
use super::super::Behavior;
use cucumber::{given, then, when};
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, OperatorItems};
use ryo_relations::CatalogService;
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, ConditionSitesService, ObservationInputsService,
    ProgramIdentityService, ProgramLineService, ProgramTextService, QueryBundleError, QueryRequest,
    QuerySyntaxService, QueryTokensService, QueryView, RyoQlSyntaxEnv, RyoQlSyntaxService,
    ValidationService,
};

/// Uses the production service implementations with observations disabled.
struct Environment;

impl RyoQlSyntaxEnv for Environment {
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}
impl CheckEnv for Environment {
    type Syntax = RyoQlSyntaxService<Self>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
    type Conditions = ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ObservationInputsService<Self::Instruments>;
    type Validation = ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Resolve a named legacy fixture into the query it originally supplied.
#[given(expr = "the typecheck input {string}")]
fn input(world: &mut Behavior, name: String) -> Result<(), String> {
    let source = match name.into_boxed_str().as_ref() {
        "valid" => {
            r#"let functions = select * from "function"; emit functions subject "file" key("span");"#
        }
        "unknown_relation" => {
            r#"let functions = select * from "nothing"; emit functions subject file key(file);"#
        }
        other => return Err(format!("unrecognised typecheck case {other}")),
    };
    source.clone_into(&mut world.source);
    Ok(())
}

/// Parse, link and summarize the retained query.
#[when("typecheck runs")]
fn run(world: &mut Behavior) -> Result<(), QueryBundleError> {
    let checker = CheckService::<Environment>::new(
        RyoQlSyntaxService::new(
            ProgramTextService::new(
                ProgramLineService::new(
                    QuerySyntaxService::new(QueryTokensService::new(Off), Off),
                    QueryTokensService::new(Off),
                    Off,
                ),
                ProgramIdentityService::new(Off),
                Off,
            ),
            Off,
        ),
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), Off),
        ConditionSitesService::new(Off),
        ObservationInputsService::new(Off),
        ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(OperatorItems::all(), Off),
            Off,
        ),
        Off,
    );
    let text = QueryView::from(world.source.as_str()).try_into()?;
    let result = checker.check(QueryRequest {
        text,
        named: vec![],
        hosted: vec![],
        observations: vec![],
    });
    world.answer = result.map_or_else(
        |error| error.to_string(),
        |query| {
            format!(
                "reads {} relations",
                checker.summary(&query).relations.len()
            )
        },
    );
    Ok(())
}

/// Compare the actual public answer to the authenticated feature row.
#[then(expr = "typecheck answers {string}")]
fn answer(world: &mut Behavior, expected: String) {
    assert_eq!(
        world.answer.as_str(),
        expected.into_boxed_str().as_ref(),
        "public typecheck answer changed"
    );
}
