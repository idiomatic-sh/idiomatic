//! Properties and diagnostics retain their producer.
use super::super::super::interface::TreeReadServicePort;
use crate::tree_read::types::*;
use instrumentation::Off;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{Count, Position};

fn check(service: &mut impl TreeReadServicePort) {
    let _sink = service.writer(8.into());
    assert_eq!(
        service.diagnostics().collect::<Vec<_>>(),
        Vec::<Diagnostic<'_>>::new()
    );
    let root = Position::from(0);
    let one = Count::from(1);
    service.enter_node(1.into(), 0.into(), 0.into());
    let prop = PropertyId::from(7);
    let recorded = PropertyText::Recorded("first".into());
    assert_ne!(service.property_of(root, prop), recorded);
    service.node_property(prop, "first".into());
    assert_eq!(service.property_of(root, prop), recorded);
    assert_eq!(
        service.node_property_fmt(prop, format_args!("value {}", 2_u16)),
        Ok(())
    );
    assert_eq!(
        service.property_of(root, prop),
        PropertyText::Recorded("value 2".into())
    );
    let meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode("code"),
    };
    assert_ne!(service.syntax_error_count(), one);
    service.diagnose(0.into(), 1.into(), "bad".into());
    assert_eq!(service.syntax_error_count(), one);
    let two = Count::from(2);
    assert_ne!(service.syntax_error_count(), two);
    service.diagnose_with_metadata(0.into(), 1.into(), "detail".into(), meta);
    assert_eq!(service.syntax_error_count(), two);
    let rejected = SyntaxAcceptance::Rejected;
    assert_ne!(service.acceptance_of(), rejected);
    service.set_syntax_acceptance(rejected);
    assert_eq!(service.acceptance_of(), rejected);
    service.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "x".into());
    service.leave_node(1.into());
    let _read = service.finished();
    assert_eq!(service.decoded_of(1.into()), TokenText::Decoded("x".into()));
    assert_eq!(
        service.embedded_segments().collect::<Vec<_>>(),
        Vec::<EmbeddedSpan>::new()
    );
    assert_eq!(
        service.diagnostics().collect::<Vec<_>>(),
        [
            Diagnostic {
                start: 0.into(),
                end: 1.into(),
                message: "bad".into(),
                metadata: DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: DiagnosticCode("unspecified")
                }
            },
            Diagnostic {
                start: 0.into(),
                end: 1.into(),
                message: "detail".into(),
                metadata: meta
            }
        ]
    );
}
#[test]
fn properties_and_diagnostics_retain_their_producer() {
    check(&mut super::super::super::factory::new(
        Off,
        ryo_table::factory::new(Off, IndexSpare::default()).row_lookup(),
        crate::numbering::factory::new(Off),
        crate::tree_lookup::factory::new(
            Off,
            ryo_table::factory::new(Off, IndexSpare::default()).row_lookup(),
            crate::numbering::factory::new(Off),
            crate::tree_text::factory::new(Off),
        ),
        crate::tree_write::factory::new(Off),
    ));
}
