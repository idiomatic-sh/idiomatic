//! A kind is attributable only when exactly one comparison names it.
use crate::cases_test as cases;
use crate::check::interface::CheckServicePort as _;
use crate::kind_conditions::interface::KindConditionsServicePort as _;
use crate::query_tokens::types::Attribution;
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn root_locations_require_exactly_one_matching_comparison() {
    let kit = Recorder::default();
    let check = cases::checker(kit.clone());
    let owner = crate::kind_conditions::factory::new(Off);
    for (where_clause, found) in [
        ("kind=\"node\"", true),
        ("field=\"node\"", true),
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
                    where_clause
                );
            }
            Attribution::Unlocated => assert!(!found),
        }
    }
    let snapshot = kit
        .snapshot()
        .expect("balanced for absent, unique and ambiguous words");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.check.locate"].calls, 4);
}

#[test]
fn checker_accepts_the_callers_grammar_and_catalog() {
    let check = cases::checker(Off);
    let query = check
        .check(cases::request(cases::ROOT, &cases::catalog(&[])))
        .expect("plain root");
    assert_eq!(
        check.locate(&query, "missing".into()),
        Attribution::Unlocated
    );
}
