//! Select real and refusing sessions through the same recorder boundary.

use crate::fixtures;
use crate::graph as setup;
use crate::recorder::Event;
use crate::recorder::EventLog;
use crate::recorder::IsolatedRecorder;
use ryo_plan::statement_typing::interface::StatementTypingServicePort;
use ryo_plan::typing::errors::TypingError;
use ryo_plan::typing::interface::TypingServicePort as _;
use ryo_plan::typing::types::LocatedFault;
use ryo_plan::typing::types::PreparedTyping;
use ryo_plan::typing::types::TypedQuery;
use ryo_plan::typing::types::TypingRefusal;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort;
use ryo_relations::description::types::HostColumnName;
use ryo_relations::description::types::HostKind;
use ryo_relations::description::types::HostRelationName;
use ryo_relations::description::types::HostedColumn;
use ryo_relations::description::types::HostedRelation;

/// Decorate the real session with a refusal after output checking.
struct RefuseOutput<S>(S);

/// Select the decorator while keeping the recorder owned by the standard session.
struct RefusingSessions<S>(S);

impl<S: TypingSessionsServicePort<Instruments = IsolatedRecorder>> TypingSessionsServicePort
    for RefusingSessions<S>
{
    type Instruments = IsolatedRecorder;

    fn instruments(&self) -> &Self::Instruments {
        self.0.instruments()
    }

    fn session(&self) -> impl StatementTypingServicePort {
        RefuseOutput(self.0.session())
    }
}

impl<S: StatementTypingServicePort> StatementTypingServicePort for RefuseOutput<S> {
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal> {
        let origin = prepared.as_ref().linked.emit_origin.clone();
        let span = prepared.as_ref().linked.emit.span;
        let typed = self.0.run_typing(prepared)?;
        Err(TypingRefusal {
            steps: typed.steps,
            fault: Box::new(LocatedFault {
                origin,
                error: TypingError::KindMismatch { span },
            }),
        })
    }
}

#[test]
fn caller_selects_the_statement_session_and_its_recorder() {
    let query = fixtures::check_query(
        "let n = select id, file, span from \"syntax-tree\";\nemit n subject file key(span);",
    );
    let standard_log = EventLog::default();
    let alternate_log = EventLog::default();
    let standard_statements = standard_log.clone();
    let alternate_statements = alternate_log.clone();
    let standard = fixtures::typing_checker(
        IsolatedRecorder(standard_log.clone()),
        ryo_plan::typing_sessions::factory::new(
            IsolatedRecorder(standard_log.clone()),
            move || setup::statement_typing(standard_statements.clone()),
        ),
    );
    let alternate = fixtures::typing_checker(
        IsolatedRecorder(alternate_log.clone()),
        RefusingSessions(ryo_plan::typing_sessions::factory::new(
            IsolatedRecorder(alternate_log.clone()),
            move || setup::statement_typing(alternate_statements.clone()),
        )),
    );
    let typed = standard.check(&query).expect("standard statement checker");
    let headings: Vec<&str> = typed.headings.iter().map(AsRef::as_ref).collect();
    assert_eq!(headings, ["id", "file", "span"]);
    assert_eq!(u64::from(typed.steps), 1);
    let events = standard_log.events();
    assert_eq!(alternate_log.events(), Vec::<Event>::new());
    assert_eq!(
        events.first(),
        Some(&Event::Enter(String::from("plan.typing")))
    );
    assert!(events.contains(&Event::Enter(String::from(
        "ryo_plan::typing::concepts::checks::service::output_headings"
    ))));
    assert_eq!(
        events.last(),
        Some(&Event::Leave {
            point: String::from("plan.typing"),
            counts: vec![(String::from("rows_in"), 1)],
        })
    );
    let fault = alternate
        .check(&query)
        .expect_err("replacement checker rejects the same query");
    assert_eq!(fault.origin, query.linked.emit_origin);
    assert_eq!(
        fault.error,
        TypingError::KindMismatch {
            span: query.linked.emit.span
        }
    );
    assert_eq!(standard_log.events(), events);
    assert_eq!(alternate_log.events(), events);

    // A refusal in the alternate session cannot affect a later standard query.
    let repeated = standard
        .check(&query)
        .expect("the original session still accepts");
    assert_eq!(repeated, typed);
    assert_eq!(
        standard_log.events(),
        [events.as_slice(), events.as_slice()].concat()
    );
    assert_eq!(alternate_log.events(), events);
}

#[test]
fn typing_counts_only_steps_completed_before_a_refusal() {
    let mut query = fixtures::check_query(
        "let n = select id, file, span, kind from \"syntax-tree\";\n\
         let bad = select file, span from n where kind = 1;\n\
         emit bad subject file key(span);",
    );
    let log = EventLog::default();
    let standard = fixtures::typing_checker(log.clone(), setup::sessions(log.clone()));
    let fault = standard.check(&query).expect_err("invalid second step");
    assert!(matches!(fault.error, TypingError::KindMismatch { .. }));
    assert_eq!(
        log.events().last(),
        Some(&Event::Leave {
            point: String::from("plan.typing"),
            counts: vec![(String::from("rows_in"), 1)],
        })
    );

    // A hosted input is already complete when statement checking starts.
    query.hosted.push(HostedRelation {
        name: HostRelationName::from(String::from("tags")),
        columns: vec![HostedColumn {
            name: HostColumnName::from(String::from("tag")),
            kind: HostKind::Text,
        }],
    });
    let hosted_fault = standard
        .check(&query)
        .expect_err("same invalid second step");
    assert_eq!(hosted_fault, fault);
    assert_eq!(
        log.events().last(),
        Some(&Event::Leave {
            point: String::from("plan.typing"),
            counts: vec![(String::from("rows_in"), 2)],
        })
    );
}
