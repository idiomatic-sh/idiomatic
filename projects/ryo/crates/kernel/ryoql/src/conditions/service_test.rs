//! A kind is attributable only when exactly one comparison names it.
use crate::cases::Environment;
use crate::{
    Attribution, Check as _, CheckService, ConditionSitesService, Conditions as _,
    ObservationInputsService, RyoQlSyntaxService, ValidationService, cases,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::OperatorItems;
use ryo_operators::operator_catalog::service::OperatorCatalogService;
use ryo_relations::CatalogService;

#[test]
fn root_locations_require_exactly_one_matching_comparison() {
    let kit = Recorder::default();
    let check = cases::checker(kit.clone());
    let owner = ConditionSitesService::new(Off);
    for (where_clause, found) in [
        ("kind=\"node\"", true),
        ("kind=\"other\"", false),
        ("kind=\"node\" and kind=\"node\"", false),
    ] {
        let root = format!(
            "let hits=select * from \"function\" where {where_clause}; emit hits subject file key(file);"
        );
        let query = check
            .check(cases::request(&root, &cases::catalog(&[])))
            .expect("valid root");
        let direct = owner.located(&query.linked, "node".into());
        assert_eq!(direct, check.locate(&query, "node".into()));
        match direct {
            Attribution::Located(origin) => {
                assert!(found);
                assert_eq!(origin.source_id.to_string(), "<query>");
                assert_eq!(
                    root.get(usize::from(origin.span.start)..usize::from(origin.span.end))
                        .expect("parser returned valid UTF-8 source boundaries")
                        .trim_end(),
                    "kind=\"node\""
                );
            }
            Attribution::Unlocated => assert!(!found),
        }
    }
    let snapshot = kit
        .snapshot()
        .expect("balanced for absent, unique and ambiguous words");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.check.locate"].calls, 3);
}

#[test]
fn checker_accepts_its_collaborators_in_a_const_constructor() {
    const fn bind(
        syntax: RyoQlSyntaxService<Environment<Off>>,
        operators: OperatorCatalogService<Off>,
        validation_operators: OperatorCatalogService<Off>,
    ) -> CheckService<Environment<Off>> {
        CheckService::new(
            syntax,
            CatalogService,
            operators,
            ConditionSitesService::new(Off),
            ObservationInputsService::new(Off),
            ValidationService::new(CatalogService, validation_operators, Off),
            Off,
        )
    }
    let check = bind(
        cases::parser(),
        OperatorCatalogService::new(OperatorItems::all(), Off),
        OperatorCatalogService::new(OperatorItems::all(), Off),
    );
    let query = check
        .check(cases::request(cases::ROOT, &cases::catalog(&[])))
        .expect("plain root");
    assert_eq!(
        check.locate(&query, "missing".into()),
        Attribution::Unlocated
    );
}
