//! A kind is attributable only when exactly one comparison names it.
use crate::{
    Attribution, Check as _, Conditions as _,
    cases::{catalog, checker, request},
};
use instrumentation::recording::Recorder;
#[test]
fn root_locations_require_exactly_one_matching_comparison() {
    let kit = Recorder::default();
    let check = checker(kit.clone());
    let owner = crate::ConditionSitesService::new(instrumentation::Off);
    for (where_clause, found) in [
        ("kind=\"node\"", true),
        ("kind=\"other\"", false),
        ("kind=\"node\" and kind=\"node\"", false),
    ] {
        let root = format!(
            "let hits=select * from \"function\" where {where_clause}; emit hits subject file key(file);"
        );
        let query = check
            .check(request(&root, &catalog(&[])))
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
    use crate::{CheckService, DocumentSyntaxService, cases::Environment};
    use instrumentation::Off;
    use ryo_operators::operator_catalog::service::OperatorCatalogService;
    const fn bind(
        syntax: DocumentSyntaxService<Environment<Off>>,
        operators: OperatorCatalogService<Off>,
        validation_operators: OperatorCatalogService<Off>,
    ) -> CheckService<Environment<Off>> {
        CheckService::new(
            syntax,
            ryo_relations::CatalogService,
            operators,
            crate::ConditionSitesService::new(Off),
            crate::ObservationInputsService::new(Off),
            crate::ValidationService::new(ryo_relations::CatalogService, validation_operators, Off),
            Off,
        )
    }
    let check = bind(
        crate::cases::parser(),
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
    );
    let query = check
        .check(request(crate::cases::ROOT, &catalog(&[])))
        .expect("plain root");
    assert_eq!(
        check.locate(&query, "missing".into()),
        Attribution::Unlocated
    );
}
