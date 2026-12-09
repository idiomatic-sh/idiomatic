//! Unit tests for `bind_request_hosts` and `number_inventory`.

use super::schema::{bind_request_hosts, number_inventory};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::{BindingLayout, HostSource, ScanBinding};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_operators::{HostedNumber, RuleOrdinal};
use ryo_plan::BindingSlice;
use ryo_relations::FileId;
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{
    CellKind, CellWord, ColumnName, Count, Shape, ShapeColumn, TableFill, WorkerShare,
};

struct MockHost {
    shapes: Vec<Shape>,
    fail: Option<FileRefusal>,
}

impl HostTables for MockHost {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        if let Some(err) = &self.fail {
            return Err(err.clone());
        }
        let mut col = fill.take();
        col.push(CellWord::from(42_u64));
        fill.column(col);
        Ok(())
    }
}

#[test]
fn bind_request_hosts_fills_valid_tables_and_preserves_host_refusal() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("n".to_owned()),
        kind: CellKind::Number,
    }]);
    let binding = ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::from([HostSource {
            supplier: Count::from(0_usize),
            table: HostedNumber::from(0_u32),
        }]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    };

    let ok_host = [MockHost {
        shapes: vec![shape.clone()],
        fail: None,
    }];
    let bound = bind_request_hosts(&binding, &ok_host, &mut buffers, &mut words, &Off).expect("ok");
    assert!(bound.contains_key(&HostedNumber::from(0_u32)));

    let err_host = [MockHost {
        shapes: vec![shape],
        fail: Some(FileRefusal::Project(ProjectRefusal::from(
            "host failed".to_owned(),
        ))),
    }];
    let err = bind_request_hosts(&binding, &err_host, &mut buffers, &mut words, &Off)
        .expect_err("must fail");
    assert!(matches!(err, FileRefusal::Project(msg) if msg.as_ref() == "host failed"));
}

#[test]
fn number_inventory_assigns_and_reuses_path_ordinals() {
    let mut paths = Vec::new();
    let mut ids = FxHashMap::default();
    let inv = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let n1 = number_inventory(&inv, &mut paths, &mut ids).expect("n1 ok");
    let n2 = number_inventory(&inv, &mut paths, &mut ids).expect("n2 ok");
    assert_eq!(n1, vec![FileId::from(0_u32), FileId::from(1_u32)]);
    assert_eq!(n2, vec![FileId::from(0_u32), FileId::from(1_u32)]);
    assert_eq!(paths.len(), 2_usize);
}
