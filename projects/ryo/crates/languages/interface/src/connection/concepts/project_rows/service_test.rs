//! Unit tests for `ProjectFileRows`.

use super::interface::ProjectRows as _;
use super::types::ProjectFileRows;
use crate::connection::concepts::project_delivery::interface::ProjectDelivery as _;
use ryo_relations::source_dependency::SourceDependencyRow;
use ryo_relations::workspace_member::WorkspaceMemberRow;
use ryo_relations::{FileId, Missing, Relation, ReportText, RowKind, Rows};

#[derive(Debug, Default, PartialEq, Eq)]
struct Recorded {
    events: Vec<String>,
}

macro_rules! recording_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::$module::$row> for Recorded {
                fn write(&mut self, _row: ::ryo_relations::$module::$row) {
                    self.events.push(format!("row:{:?}", Relation::$variant));
                }

                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    self.events.push(format!(
                        "partial:{:?}:{}:{:?}",
                        Relation::$variant,
                        <&str>::from(report),
                        missing
                    ));
                }

                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    self.events.push(format!(
                        "partial_at:{:?}:{}:{}:{:?}",
                        Relation::$variant,
                        u32::from(file),
                        <&str>::from(report),
                        missing
                    ));
                }
            }
        )* )*
    };
}

ryo_relations::each_relation!(recording_rows);

#[test]
fn drains_rows_and_partials_in_emission_order() {
    let mut sink = ProjectFileRows::new();
    Rows::<WorkspaceMemberRow>::write(
        &mut sink,
        WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(2_u32),
        },
    );
    Rows::<SourceDependencyRow>::partial(
        &mut sink,
        ReportText::from("unresolved import"),
        Missing::Any,
    );
    Rows::<WorkspaceMemberRow>::partial_at(
        &mut sink,
        FileId::from(7_u32),
        ReportText::from("missing member"),
        Missing::Kind(RowKind::from("member")),
    );
    Rows::<SourceDependencyRow>::partial_at(
        &mut sink,
        FileId::from(9_u32),
        ReportText::from("dynamic path"),
        Missing::Any,
    );

    let mut recorded = Recorded::default();
    sink.drain_into(&mut recorded);

    assert_eq!(
        recorded.events,
        vec![
            "row:WorkspaceMember".to_owned(),
            "partial:SourceDependency:unresolved import:Any".to_owned(),
            "partial_at:WorkspaceMember:7:missing member:Kind(RowKind(\"member\"))".to_owned(),
            "partial_at:SourceDependency:9:dynamic path:Any".to_owned(),
        ],
        "drain_into forwards rows and partials in exact emission order"
    );

    let mut second = Recorded::default();
    sink.drain_into(&mut second);
    assert!(
        second.events.is_empty(),
        "second drain_into after draining emits nothing"
    );
}

#[derive(Default, Clone)]
struct DeliveryProbe(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl instrumentation::Instruments for DeliveryProbe {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.project.delivery")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.project.delivery")
        );
        let [count] = counts else {
            panic!("expected one batch count")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"entries"));
        assert_eq!(u64::from(count.value), 2);
        let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    fn outcome(&self, _point: Self::Start, _outcome: instrumentation::OutcomeName) {}
}

#[test]
fn validated_delivery_counts_only_nonempty_batches_and_includes_partial_scope() {
    let probe = DeliveryProbe::default();
    let mut recorded = Recorded::default();
    let mut rows = ProjectFileRows::new();
    Rows::<SourceDependencyRow>::partial_at(
        &mut rows,
        FileId::from(7),
        ReportText::from("gap"),
        Missing::Any,
    );
    rows.write(WorkspaceMemberRow {
        workspace: FileId::from(4),
        package: FileId::from(9),
    });
    let delivery = super::service::ProjectDeliveryService::new(probe.clone());
    delivery.deliver(rows, &mut recorded);
    delivery.deliver(ProjectFileRows::new(), &mut recorded);
    assert_eq!(probe.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        recorded.events,
        [
            "partial_at:SourceDependency:7:gap:Any",
            "row:WorkspaceMember"
        ]
    );
}
