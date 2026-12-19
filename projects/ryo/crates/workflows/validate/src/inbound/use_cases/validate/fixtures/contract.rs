//! Complete validation outcomes shared by implementations of the use case.
use super::super::errors::ValidateError;
use super::super::interface::ValidateUseCase;
use super::super::types::{ValidateReport, ValidateRequest};
use super::{
    SAMPLE_ROOT, ScriptedInput, input_admission_fault, input_check_refusal,
    input_judge_typed_refusal, input_missing_emit, input_unknown_kind_anonymous_untraced,
    input_unknown_kind_named, input_unknown_kind_unlocated, input_unplanned, input_unplanned_pack,
    input_valid_report,
};
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::run::types::StepCount;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::RefusedQuery;
use ryo_ryoql::query_tokens::types::{Attribution, RefusalMessage};

fn unknown_reason() -> RefusalMessage {
    RefusalMessage::from(String::from("kind `bogus_kind` names no kind of demo"))
}

fn admission_error() -> RefusedQuery {
    let step_span = super::span(7, 12);
    let mut admission_error = RefusedQuery::from(CheckError::Invalid {
        span: step_span,
        message: RefusalMessage::from(String::from("step 2: missing input")),
    });
    admission_error.origin =
        Attribution::Located(super::located_origin("modules/step.ryoql", 7, 12));

    admission_error
}

/// Requests exercising the configured workflow and both real adapters.
pub(crate) const CASES: &[Case<ValidateRequest, ValidateReport, ValidateError>] = &[
    Case {
        name: CaseName("read syntax node IDs and kinds"),
        word: Word::Succeeds,
        input: || super::plain_request(SAMPLE_ROOT),
        expect: Expect::Value(|| ValidateReport {
            relations: vec![RelationName::from(String::from("syntax-tree"))],
            operators: vec![OperatorName::Select],
            steps: StepCount::from(2_u64),
        }),
    },
    Case {
        name: CaseName("refuse a reference to an unlinked relation"),
        word: Word::Refuses,
        input: || {
            super::plain_request(
                "let nodes = select id from \"missing\";\nemit nodes subject id key(id);",
            )
        },
        expect: Expect::Error(|| {
            let mut error = RefusedQuery::from(CheckError::UnknownRelation {
                name: RelationName::from(String::from("missing")),
                span: super::span(27, 36),
            });
            error.origin = Attribution::Located(super::located_origin("<query>", 0, 37));
            ValidateError::Refused { error }
        }),
    },
];

/// Complete collaborator scripts and resulting reports or errors.
pub(crate) const SCRIPTED_CASES: &[Case<ScriptedInput, ValidateReport, ValidateError>] = &[
    Case {
        name: CaseName("valid query returns summary relations, operators, and judge step count"),
        word: Word::Succeeds,
        input: input_valid_report,
        expect: Expect::Value(|| ValidateReport {
            relations: vec![
                RelationName::from(String::from("syntax-tree")),
                RelationName::from(String::from("syntax-child")),
            ],
            operators: vec![OperatorName::Select, OperatorName::Project],
            steps: StepCount::from(5_u64),
        }),
    },
    Case {
        name: CaseName("front check refusal becomes ValidateError::Refused"),
        word: Word::Refuses,
        input: input_check_refusal,
        expect: Expect::Error(|| ValidateError::Refused {
            error: RefusedQuery::from(CheckError::Invalid {
                span: super::span(4, 9),
                message: RefusalMessage::from(String::from("bad relation")),
            }),
        }),
    },
    Case {
        name: CaseName("judge typed refusal becomes ValidateError::Refused"),
        word: Word::Refuses,
        input: input_judge_typed_refusal,
        expect: Expect::Error(|| ValidateError::Refused {
            error: RefusedQuery::from(CheckError::Invalid {
                span: super::span(12, 18),
                message: RefusalMessage::from(String::from("column mismatch")),
            }),
        }),
    },
    Case {
        name: CaseName("unknown kind in named source uses comparison span"),
        word: Word::Refuses,
        input: input_unknown_kind_named,
        expect: Expect::Error(|| ValidateError::UnknownKind {
            reason: unknown_reason(),
            origin: Attribution::Located(super::located_origin("rules/check.ryoql", 15, 29)),
            span: super::span(15, 29),
        }),
    },
    Case {
        name: CaseName("unknown kind unlocated uses full root byte range"),
        word: Word::Refuses,
        input: input_unknown_kind_unlocated,
        expect: Expect::Error(|| ValidateError::UnknownKind {
            reason: unknown_reason(),
            origin: Attribution::Unlocated,
            span: super::whole_sample_span(),
        }),
    },
    Case {
        name: CaseName("unknown kind in anonymous untraced root uses full root byte range"),
        word: Word::Refuses,
        input: input_unknown_kind_anonymous_untraced,
        expect: Expect::Error(|| ValidateError::UnknownKind {
            reason: unknown_reason(),
            origin: Attribution::Located(super::located_origin(
                super::anonymous_source_str(),
                5,
                11,
            )),
            span: super::whole_sample_span(),
        }),
    },
    Case {
        name: CaseName("unplanned lowering error becomes Uncompilable over full root"),
        word: Word::Fails,
        input: input_unplanned,
        expect: Expect::Error(|| ValidateError::Uncompilable {
            error: RefusedQuery::from(CheckError::Invalid {
                span: super::whole_sample_span(),
                message: RefusalMessage::from(String::from(
                    "unplanned query computed column without a name",
                )),
            }),
        }),
    },
    Case {
        name: CaseName("missing emit becomes Uncompilable over full root"),
        word: Word::Fails,
        input: input_missing_emit,
        expect: Expect::Error(|| ValidateError::Uncompilable {
            error: RefusedQuery::from(CheckError::Invalid {
                span: super::whole_sample_span(),
                message: RefusalMessage::from(String::from("missing query emit")),
            }),
        }),
    },
    Case {
        name: CaseName("unplanned pack becomes Uncompilable over full root"),
        word: Word::Fails,
        input: input_unplanned_pack,
        expect: Expect::Error(|| ValidateError::Uncompilable {
            error: RefusedQuery::from(CheckError::Invalid {
                span: super::whole_sample_span(),
                message: RefusalMessage::from(String::from(
                    "unplanned pack_a computed column without a name",
                )),
            }),
        }),
    },
    Case {
        name: CaseName("admission fault preserves message, module origin, and span 7..12"),
        word: Word::Fails,
        input: input_admission_fault,
        expect: Expect::Error(|| ValidateError::Uncompilable {
            error: admission_error(),
        }),
    },
];

pub(crate) fn check(
    subject: &impl ValidateUseCase,
    request: ValidateRequest,
) -> Result<ValidateReport, ValidateError> {
    subject.validate(request)
}
