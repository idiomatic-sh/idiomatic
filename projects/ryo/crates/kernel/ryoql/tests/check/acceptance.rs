//! Bind the original Gherkin examples to the public parser and checker.
use super::super::Behavior;
use cucumber::{given, then, when};
use instrumentation::Off;
use ryo_operators::OperatorCatalogService;
use ryo_relations::CatalogService;
use ryo_ryoql::{
    Check as _, CheckEnv, CheckService, DocumentSyntaxEnv, DocumentSyntaxService, QueryRequest,
    QueryView,
};

/// Uses the production service implementations with observations disabled.
struct Environment;

impl DocumentSyntaxEnv for Environment {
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
    type Instruments = Off;
}
impl CheckEnv for Environment {
    type Syntax = DocumentSyntaxService<Self>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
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
fn run(world: &mut Behavior) -> Result<(), ryo_ryoql::QueryBundleError> {
    let checker = CheckService::<Environment>::new(
        DocumentSyntaxService::new(
            ryo_ryoql::ProgramTextService::new(
                ryo_ryoql::ProgramLineService::new(
                    ryo_ryoql::QuerySyntaxService::new(
                        ryo_ryoql::QueryTokensService::new(Off),
                        Off,
                    ),
                    ryo_ryoql::QueryTokensService::new(Off),
                    Off,
                ),
                ryo_ryoql::ProgramIdentityService::new(Off),
                Off,
            ),
            Off,
        ),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        ryo_ryoql::ConditionSitesService::new(Off),
        ryo_ryoql::ObservationInputsService::new(Off),
        ryo_ryoql::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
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
