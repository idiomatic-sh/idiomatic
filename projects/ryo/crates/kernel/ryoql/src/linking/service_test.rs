//! Linking names where a refusal is and which module an import reads, calling no parser.
use super::errors::LinkingError;
use super::interface::LinkingServicePort;
use super::schema::ResolvedImport;
use crate::linking::types::ImportSource;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenName;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::borrow::Cow;

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// An import of a module with an id.
    NamedModule,
    /// An import of a module whose id is blank.
    BlankModule,
    /// A refusal located in a source.
    LocatedRefusal,
}

/// The id of the module the import reads.
type Value = Cow<'static, str>;
type Failure = LinkingError;
/// What a row asks of the service.
type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn import(module: &str) -> ImportDeclaration {
    ImportDeclaration {
        alias: WrittenName::from(String::from("alias")),
        module: WrittenLiteral::from(String::from(module)),
        span: fixture_span(),
    }
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let root = QuerySourceId::from(QueryView::from("root"));
    match scenario {
        Scenario::NamedModule => ResolvedImport::try_from(ImportSource {
            source: &root,
            import: &import("module"),
        })
        .map(|target| target.0)
        .map(|id| Cow::Owned(id.to_string())),
        Scenario::BlankModule => ResolvedImport::try_from(ImportSource {
            source: &root,
            import: &import(" "),
        })
        .map(|target| target.0)
        .map(|id| Cow::Owned(id.to_string())),
        Scenario::LocatedRefusal => Err(LinkFailure::from(LinkRefusal {
            source_id: &root,
            span: fixture_span(),
            trace: &[],
            message: "refused",
        })
        .0),
    }
}

#[test]
fn an_import_reads_the_module_it_names() {
    assert_eq!(
        subject(Scenario::NamedModule).expect("original case succeeds"),
        Cow::Borrowed("module")
    );
}

#[test]
fn an_import_of_a_blank_module_id_is_refused_at_the_import() {
    let error = &subject(Scenario::BlankModule).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, message }
        if origin.span == fixture_span()
        && AsRef::<[QueryTraceSite]>::as_ref(&origin.trace).is_empty()
        && message.as_ref() == "invalid module id: query source id is blank"
    ));
}

#[test]
fn a_located_refusal_keeps_its_source_span_and_message() {
    let error = &subject(Scenario::LocatedRefusal).expect_err("original case is refused");
    assert!(
        matches!(error, LinkingError::Located { origin, message } if origin.span == fixture_span() && <&str>::from(QueryView::from(origin.source_id.as_ref())) == "root" && message.as_ref() == "refused")
    );
}

#[test]
fn nested_calls_append_both_sites_and_balance_failed_resolution() {
    let kit = Recorder::default();
    let links = crate::linking::factory::new(kit.clone());
    let root = QuerySourceId::from(QueryView::from("root"));
    let parent = links
        .link_call(
            &root,
            &links.resolve_import(&root, &import("parent")),
            crate::cases::span(15, 20),
            &[],
        )
        .expect("root import");
    let child = links
        .link_call(
            &parent.target,
            &links.resolve_import(&parent.target, &import("child")),
            crate::cases::span(24, 27),
            &parent.trace,
        )
        .expect("child import");
    assert_eq!(child.trace.len(), 4);
    assert_eq!(&child.trace[..2], parent.trace.as_ref());
    assert_eq!(child.trace[2].span, fixture_span());
    assert_eq!(child.trace[3].span, crate::cases::span(24, 27));
    assert_eq!(child.trace[3].source_id, parent.target);
    assert_eq!(child.trace[3].target_id, child.target);
    let refusal = LinkFailure::from(LinkRefusal {
        source_id: &child.target,
        span: fixture_span(),
        trace: &child.trace,
        message: "nested refusal",
    })
    .0;
    let LinkingError::Located { origin, .. } = refusal;
    let copy = origin.clone();
    assert_eq!(
        AsRef::<[QueryTraceSite]>::as_ref(&origin.trace),
        child.trace.as_ref()
    );
    assert!(std::ptr::eq(
        AsRef::<[QueryTraceSite]>::as_ref(&origin.trace),
        AsRef::<[QueryTraceSite]>::as_ref(&copy.trace)
    ));
    assert!(matches!(
        links.link_call(
            &root,
            &links.resolve_import(&root, &import(" ")),
            fixture_span(),
            &[]
        ),
        Err(LinkingError::Located { .. })
    ));
    let snapshot = kit.snapshot().expect("balanced imported calls");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::linking::service::link_call"];
    assert_eq!(point.calls, 3);
}

fn check(service: &impl LinkingServicePort) {
    let id = QuerySourceId::from(QueryView::from("origin"));
    let answer = service
        .link_call(
            &id,
            &service.resolve_import(&id, &import("dest")),
            fixture_span(),
            &[],
        )
        .expect("named import");
    assert_eq!(answer.target.as_ref(), "dest");
    assert_eq!(answer.trace.len(), 2);
    assert_eq!(
        service
            .link_call(
                &id,
                &service.resolve_import(&id, &import(" ")),
                fixture_span(),
                &[]
            )
            .expect_err("blank target")
            .to_string(),
        "invalid module id: query source id is blank"
    );
}
#[test]
fn selected_service_contract() {
    check(&super::factory::new(Off));
}
