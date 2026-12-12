//! Unit tests for Wave C3d prefix expansion helpers (`Extend`, `GroupCount`, `Union`).

use super::service::{compile_extend_values, intern_text};
use crate::compare::types::{LiteralText, PlanConstant, PlanNumber};
use crate::operator_catalog::collections::operators::extend::item::ExtendArguments;
use crate::operator_catalog::concepts::arguments::types::ExtendedValue;
use crate::prepare::concepts::prefix::schema::PrefixCompiler;
use crate::prepare::concepts::prefix::types::{PrefixOutCol, PrefixTextId};
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_symbols::{Lookup, TextBytes, TextCount, TextId, TextLookup};
use ryo_table::{CellKind, CellWord, ColumnName};

struct EmptyLookup;

impl Lookup for EmptyLookup {
    fn find(&self, _text: TextBytes<'_>) -> TextLookup {
        TextLookup::Missing
    }
    fn text(&self, _id: TextId) -> TextBytes<'_> {
        TextBytes::from([].as_slice())
    }
    fn count(&self) -> TextCount {
        TextCount::from(0_u64)
    }
}

#[test]
fn extend_values_handle_number_flag_text_and_reject_absent() {
    let mut compiler = PrefixCompiler::default();
    let args = ExtendArguments {
        from: StepNumber::from(0_usize),
        values: vec![
            ExtendedValue {
                name: ColumnName::from("n".to_owned()),
                value: PlanConstant::Number(PlanNumber::Whole(7_i64.into())),
            },
            ExtendedValue {
                name: ColumnName::from("f".to_owned()),
                value: PlanConstant::Text(LiteralText::from("true".to_owned())),
            },
            ExtendedValue {
                name: ColumnName::from("s".to_owned()),
                value: PlanConstant::Text(LiteralText::from("hello".to_owned())),
            },
        ],
    };
    let cols = compile_extend_values(&args, &EmptyLookup, &mut compiler).expect("valid extend");
    assert_eq!(
        cols,
        vec![
            PrefixOutCol::Const(CellKind::Number, CellWord::from(7_u64)),
            PrefixOutCol::Const(CellKind::Flag, CellWord::from(1_u64)),
            PrefixOutCol::ConstText(PrefixTextId(0)),
        ]
    );
    assert_eq!(
        intern_text(&mut compiler, b"hello".as_slice().into()),
        Some(PrefixTextId(0))
    );

    let invalid = ExtendArguments {
        from: StepNumber::from(0_usize),
        values: vec![ExtendedValue {
            name: ColumnName::from("bad".to_owned()),
            value: PlanConstant::Absent,
        }],
    };
    assert!(compile_extend_values(&invalid, &EmptyLookup, &mut compiler).is_none());
}
