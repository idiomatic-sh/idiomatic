//! Sibling error proofs covering every [`PlanError`] and [`PlanLoweringError`] variant.
use crate::lower::errors::PackAlias;
use crate::lower::errors::PlanError;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::UnknownField;
use crate::lower::errors::UnknownKind;
use crate::lower::errors::UnplannedLine;
use crate::lower::errors::UnplannedPack;
use crate::lower::errors::WrittenText;
use ryo_operators::operator_catalog::errors::NoColumnNamedFault;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::description::types::FieldWord;
use ryo_relations::description::types::KindWord;
use ryo_relations::description::types::LanguageName;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::ByteOffset;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_ryoql::query_tokens::types::RefusalMessage;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

#[test]
fn plan_error_formats_and_matches_every_variant() {
    let variants = [
        PlanError::Admission {
            step: StepNumber::from(2_usize),
            origin: Attribution::Unlocated,
            span: QuerySpan {
                start: ByteOffset::from(0_usize),
                end: ByteOffset::from(4_usize),
            },
            fault: OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: ColumnName::from(String::from("missing")),
                shape: Shape::from(Vec::new()),
            })),
        },
        PlanError::MissingEmit,
        PlanError::UnknownField(UnknownField {
            word: FieldWord::from(String::from("typo")),
            languages: vec![LanguageName::from(String::from("alpha"))],
        }),
        PlanError::UnknownKind(UnknownKind {
            word: KindWord::from(String::from("gamma")),
            languages: vec![
                LanguageName::from(String::from("alpha")),
                LanguageName::from(String::from("beta")),
            ],
        }),
        PlanError::Unplanned(PlanLoweringError::Unread(WrittenText::from(String::from(
            "bad syntax",
        )))),
        PlanError::Refused(CheckError::Invalid {
            span: QuerySpan {
                start: ByteOffset::from(0_usize),
                end: ByteOffset::from(1_usize),
            },
            message: RefusalMessage::from(String::from("typed fault")),
        }),
        PlanError::UnplannedPack(UnplannedPack {
            lines: vec![
                UnplannedLine {
                    alias: PackAlias::from(String::from("producer 0")),
                    reason: PlanLoweringError::UnknownStep(WrittenText::from(String::from("s"))),
                },
                UnplannedLine {
                    alias: PackAlias::from(String::from("query")),
                    reason: PlanLoweringError::OperatorArgument {
                        operator: WrittenText::from(String::from("rows")),
                        argument: WrittenText::from(String::from("from")),
                    },
                },
            ],
        }),
    ];

    for variant in &variants {
        match variant {
            PlanError::Admission { step, .. } => {
                assert_eq!(*step, StepNumber::from(2_usize));
                assert!(variant.to_string().contains("step 2:"));
            }
            PlanError::MissingEmit => assert_eq!(variant.to_string(), "missing query emit"),
            PlanError::UnknownField(_) => {
                assert_eq!(variant.to_string(), "field `typo` names no field of alpha");
            }
            PlanError::UnknownKind(_) => {
                assert_eq!(
                    variant.to_string(),
                    "kind `gamma` names no kind of alpha, beta"
                );
            }
            PlanError::Unplanned(_) => {
                assert_eq!(
                    variant.to_string(),
                    "unplanned query query not read: bad syntax"
                );
            }
            PlanError::Refused(_) => assert!(variant.to_string().contains("typed fault")),
            PlanError::UnplannedPack(_) => {
                assert_eq!(
                    variant.to_string(),
                    "unplanned producer 0 unknown step s\nunplanned query operator rows: argument from"
                );
            }
        }
    }
}

#[test]
fn lowering_errors_preserve_names_and_display_messages() {
    let lowering_variants = [
        (
            PlanLoweringError::UnknownParameter(WrittenText::from(String::from("p"))),
            "unplanned query unknown parameter p",
        ),
        (
            PlanLoweringError::NotGiven(WrittenText::from(String::from("limit"))),
            "unplanned query no caller gives limit",
        ),
        (
            PlanLoweringError::UnknownFragment(WrittenText::from(String::from("f"))),
            "unplanned query no fragment f",
        ),
        (
            PlanLoweringError::RelationArgument(WrittenText::from(String::from("rel"))),
            "unplanned query relation argument rel",
        ),
        (
            PlanLoweringError::UnnamedColumn,
            "unplanned query computed column without a name",
        ),
    ];
    let PlanLoweringError::UnknownParameter(parameter) = &lowering_variants[0].0 else {
        panic!("expected parameter fault")
    };
    assert_eq!(parameter.as_ref(), "p");
    let PlanLoweringError::UnknownFragment(fragment) = &lowering_variants[2].0 else {
        panic!("expected fragment fault")
    };
    assert_eq!(fragment.as_ref(), "f");
    for (reason, expected) in lowering_variants {
        assert_eq!(PlanError::Unplanned(reason).to_string(), expected);
    }
}
