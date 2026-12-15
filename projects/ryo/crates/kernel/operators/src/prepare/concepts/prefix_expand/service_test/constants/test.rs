use super::super::super::interface::PrefixExpandServicePort;
use crate::compare::types::{LiteralText, PlanConstant, PlanNumber};
use crate::operands::types::ExtendedValue;
use crate::operator_catalog::types::ExtendArguments;
use crate::prepare::concepts::prefix::schema::PrefixCompiler;
use crate::prepare::concepts::prefix::types::{Lowering, PrefixOutCol, PrefixTextId};
use crate::prepare::concepts::{prefix_anchors, prefix_fields, prefix_predicates};
use crate::steps::types::StepNumber;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, CellWord, ColumnName};

#[test]
fn extend_values_handle_number_flag_text_and_reject_absent() {
    let words = ryo_symbols::factory::new(Off);
    check(&super::super::super::factory::new(
        Off,
        words,
        prefix_predicates::factory::new(Off),
        prefix_anchors::factory::new(Off, prefix_fields::factory::new(Off)),
    ));
}

fn check(binder: &impl PrefixExpandServicePort) {
    let dictionary = InternServicePort::layer(
        &ryo_symbols::factory::new(Off),
        &FrozenDictionary::default(),
    );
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
    assert_eq!(
        binder.compile_extend_values(&args, &dictionary, &mut compiler),
        Lowering::Compiled(vec![
            PrefixOutCol::Const(CellKind::Number, CellWord::from(7_u64)),
            PrefixOutCol::Const(CellKind::Flag, CellWord::from(1_u64)),
            PrefixOutCol::ConstText(PrefixTextId(0)),
        ])
    );
    assert_eq!(
        Option::<Vec<PrefixOutCol>>::from(binder.compile_extend_values(
            &args,
            &dictionary,
            &mut compiler
        ))
        .expect("repeated constants")[2],
        PrefixOutCol::ConstText(PrefixTextId(0))
    );

    let invalid = ExtendArguments {
        from: StepNumber::from(0_usize),
        values: vec![ExtendedValue {
            name: ColumnName::from("bad".to_owned()),
            value: PlanConstant::Absent,
        }],
    };
    assert_eq!(
        binder.compile_extend_values(&invalid, &dictionary, &mut compiler),
        Lowering::Declined
    );
}
