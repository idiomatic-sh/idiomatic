use crate::{
    table::errors::TableError, table::schema::Shape, table::types::CellKind,
    table::types::ShapeColumn,
};

#[test]
fn each_refusal_prints_its_text() {
    let schema = |name: &str, kind| {
        Shape::from(vec![ShapeColumn {
            name: name.to_owned().into(),
            kind,
        }])
    };
    let errors = [
        TableError::NoSuchColumn {
            name: "a".to_owned().into(),
            shape: schema("b", CellKind::Number),
        },
        TableError::WrongColumnCount {
            filled: 1.into(),
            shape: 2.into(),
        },
        TableError::UnequalColumnLengths,
        TableError::ProviderShapesDiffer {
            existing: schema("b", CellKind::Number),
            incoming: schema("a", CellKind::Symbol),
        },
        TableError::ShapesDiffer,
        TableError::TooManyRows,
        TableError::MissingPublicNull,
        TableError::UnboundFile { file: 2.into() },
        TableError::UnboundNode { node: 3.into() },
        TableError::UnboundWord { word: 4.into() },
    ];
    for error in errors {
        let expected = match &error {
            TableError::NoSuchColumn { name, .. } => {
                assert_eq!(name.as_ref(), "a");
                r#"no column a in ["b"]"#
            }
            TableError::WrongColumnCount { filled, shape } => {
                assert_eq!((usize::from(*filled), usize::from(*shape)), (1, 2));
                "invalid column count"
            }
            TableError::UnequalColumnLengths => "unequal column lengths",
            TableError::ProviderShapesDiffer { .. } => {
                r#"file frontier schema differs between providers: existing ["b"] [Num], incoming ["a"] [Sym]"#
            }
            TableError::ShapesDiffer => "frontier schema differs from its prepared step",
            TableError::TooManyRows => "closed population exceeds address space",
            TableError::MissingPublicNull => "missing public null symbol",
            TableError::UnboundFile { file } => {
                assert_eq!(u64::from(*file), 2);
                "unbound file on handoff"
            }
            TableError::UnboundNode { node } => {
                assert_eq!(u64::from(*node), 3);
                "unbound node origin on file handoff"
            }
            TableError::UnboundWord { word } => {
                assert_eq!(u64::from(*word), 4);
                "unbound symbol on handoff"
            }
        };
        assert_eq!(error.to_string(), expected, "text of {error:?}");
    }
}

#[test]
fn alternate_provider_diagnostics_indent_schema_items() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "column".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let error = TableError::ProviderShapesDiffer {
        existing: shape.clone(),
        incoming: shape,
    };
    let schema = "[\n    \"column\",\n] [\n    Num,\n]";
    assert_eq!(
        format!("{error:#}"),
        format!(
            "file frontier schema differs between providers: existing {schema}, incoming {schema}"
        )
    );
}
