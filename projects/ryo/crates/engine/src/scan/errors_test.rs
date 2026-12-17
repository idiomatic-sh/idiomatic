//! Exhaustive variant coverage and formatting tests for `scan` error types.

use super::errors::{
    BindingRefusal, FileRefusal, PartialCause, ProjectRefusal, ProviderFault, ScanError,
};
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::errors::WalkError;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_table::table::{errors::TableError, schema::Shape, types::ColumnName};

#[test]
fn provider_fault_covers_all_variants() {
    let variants = [
        ProviderFault::FileNotVisited,
        ProviderFault::NodeOfAnotherFile,
        ProviderFault::NodeOutsideTable,
        ProviderFault::SpanOutsideFile,
    ];
    let mut labels = Vec::new();
    for fault in variants {
        let label = match fault {
            ProviderFault::FileNotVisited => "file-not-visited",
            ProviderFault::NodeOfAnotherFile => "node-other-file",
            ProviderFault::NodeOutsideTable => "node-outside",
            ProviderFault::SpanOutsideFile => "span-outside",
        };
        labels.push(label);
        assert_ne!(fault.to_string(), "");
    }
    assert_eq!(labels.len(), 4_usize);
}

#[test]
fn file_refusal_covers_all_variants() {
    let binding_refusal = BindingRefusal::from("unbound rule".to_owned());
    assert_eq!(binding_refusal.as_ref(), "unbound rule");
    let binding_roundtrip = String::from(binding_refusal.clone());
    assert_eq!(binding_roundtrip, "unbound rule");

    let project_refusal = ProjectRefusal::from("missing project".to_owned());
    assert_eq!(project_refusal.as_ref(), "missing project");
    let project_roundtrip = String::from(project_refusal.clone());
    assert_eq!(project_roundtrip, "missing project");

    let variants = [
        FileRefusal::OverBudget,
        FileRefusal::IncompleteFill,
        FileRefusal::Operator(OperatorFault::MissingInput),
        FileRefusal::Answer(ToolMessage::from("bad answer".to_owned())),
        FileRefusal::Fill {
            relation: RelationName::from("rel".to_owned()),
            error: TableError::NoSuchColumn {
                name: ColumnName::from("c".to_owned()),
                shape: Shape::from(Vec::new()),
            },
        },
        FileRefusal::Provider {
            language: LanguageName::from("lang".to_owned()),
            relation: RelationName::from("rel".to_owned()),
            fault: ProviderFault::FileNotVisited,
        },
        FileRefusal::Relation {
            relation: RelationName::from("rel".to_owned()),
            cause: PartialCause::from("unavailable".to_owned()),
        },
        FileRefusal::Unbound(binding_refusal),
        FileRefusal::Project(project_refusal),
        FileRefusal::Table(TableError::NoSuchColumn {
            name: ColumnName::from("c".to_owned()),
            shape: Shape::from(Vec::new()),
        }),
    ];

    let mut labels = Vec::new();
    for refusal in variants {
        let label = match &refusal {
            FileRefusal::OverBudget => "over-budget",
            FileRefusal::IncompleteFill => "incomplete-fill",
            FileRefusal::Operator(_) => "operator",
            FileRefusal::Answer(_) => "answer",
            FileRefusal::Fill { .. } => "fill",
            FileRefusal::Provider { .. } => "provider",
            FileRefusal::Relation { .. } => "relation",
            FileRefusal::Unbound(_) => "unbound",
            FileRefusal::Project(_) => "project",
            FileRefusal::Table(_) => "table",
        };
        labels.push(label);
        assert_ne!(refusal.to_string(), "");
    }
    assert_eq!(labels.len(), 10_usize);
}

#[test]
fn scan_error_covers_all_variants() {
    let errors = [
        ScanError::NotDelivered,
        ScanError::Walk(WalkError::Unsupported),
        ScanError::ProjectTablesServicePort(FileRefusal::OverBudget),
    ];
    let mut labels = Vec::new();
    for err in errors {
        let label = match &err {
            ScanError::NotDelivered => "not-delivered",
            ScanError::Walk(_) => "walk",
            ScanError::ProjectTablesServicePort(_) => "project-tables",
        };
        labels.push(label);
        assert_ne!(err.to_string(), "");
    }
    assert_eq!(labels.len(), 3_usize);
}
