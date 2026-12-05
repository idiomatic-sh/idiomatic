use crate::{CellKind, Shape, ShapeColumn, TableError};

#[test]
fn each_refusal_prints_its_text() {
    let shape = |name: &str, kind| {
        Shape::from(vec![ShapeColumn {
            name: name.to_owned().into(),
            kind,
        }])
    };
    let cases = [
        (
            TableError::NoSuchColumn {
                name: "a".to_owned().into(),
                shape: shape("b", CellKind::Number),
            },
            r#"no column a in ["b"]"#,
        ),
        (
            TableError::WrongColumnCount {
                filled: 1.into(),
                shape: 2.into(),
            },
            "invalid column count",
        ),
        (TableError::UnequalColumnLengths, "unequal column lengths"),
        (
            TableError::ProviderShapesDiffer {
                existing: shape("b", CellKind::Number),
                incoming: shape("a", CellKind::Symbol),
            },
            r#"file frontier schema differs between providers: existing ["b"] [Num], incoming ["a"] [Sym]"#,
        ),
        (
            TableError::ShapesDiffer,
            "frontier schema differs from its prepared step",
        ),
        (
            TableError::TooManyRows,
            "closed population exceeds address space",
        ),
        (TableError::MissingPublicNull, "missing public null symbol"),
        (
            TableError::UnboundFile { file: 2.into() },
            "unbound file on handoff",
        ),
        (
            TableError::UnboundNode { node: 3.into() },
            "unbound node origin on file handoff",
        ),
        (
            TableError::UnboundWord { word: 4.into() },
            "unbound symbol on handoff",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected, "text of {error:?}");
    }
}
