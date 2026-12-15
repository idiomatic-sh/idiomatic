//! Unit tests for Wave C3d prefix expansion helpers (`Extend`, `GroupCount`, `Union`).

use super::interface::PrefixExpandServicePort as _;
use super::service::intern_text;
use crate::compare::types::{LiteralText, PlanConstant, PlanNumber};
use crate::operands::types::ExtendedValue;
use crate::operator_catalog::types::ExtendArguments;
use crate::prepare::concepts::prefix::schema::PrefixCompiler;
use crate::prepare::concepts::prefix::types::{PrefixOutCol, PrefixTextId};
use crate::steps::types::StepNumber;
use ryo_table::table::types::{CellKind, CellWord, ColumnName};

#[test]
fn extend_values_handle_number_flag_text_and_reject_absent() {
    let words = ryo_symbols::factory::new(instrumentation::Off);
    let binder = crate::PrepareService::new(
        crate::test_worker::kernels(words.clone(), instrumentation::Off),
        words,
        instrumentation::Off,
    );
    let dictionary = ryo_symbols::intern::interface::InternServicePort::layer(
        &ryo_symbols::factory::new(instrumentation::Off),
        &ryo_symbols::lookup::types::FrozenDictionary::default(),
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
    let cols = binder
        .compile_extend_values(&args, &dictionary, &mut compiler)
        .expect("valid extend");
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
    assert!(
        binder
            .compile_extend_values(&invalid, &dictionary, &mut compiler)
            .is_none()
    );
}

#[test]
fn register_union_matcher_declines_an_empty_union_without_visiting_branches() {
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
    let _dictionary = ryo_symbols::intern::interface::InternServicePort::layer(
        &ryo_symbols::factory::new(instrumentation::Off),
        &ryo_symbols::lookup::types::FrozenDictionary::default(),
    );
    let mut compiler = PrefixCompiler::default();
    let binding = owner.register_union_matcher(&[], &mut compiler, |_, _| {
        panic!("empty union has no branches to bind")
    });
    assert!(binding.is_none());
    assert_eq!(compiler.matchers.len(), 0);
    let recording = kit.snapshot().expect("registration closes on decline");
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_expand::service::register_union_matcher"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Declined"], 1);
}
