//! The fake of the `judge` port: what the core's tests stand in for it with.

#![expect(
    unreachable_pub,
    reason = "port fake template requires pub struct JudgeFake inside cfg(test) pub(crate) fixtures"
)]

use super::super::interface::JudgePort;
use crate::outbound::check::fixtures::fake::{
    CallLog, CallStep, NoopInstruments, real_check_service,
};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{JudgedQuery, Lower as _, LowerParts, LowerService, PlanError};
use ryo_relations::{CatalogService, DescriptionService, KindVocabularies, TermsService};
use ryo_ryoql::{Check as _, CheckedQuery, QueryRequest, QueryView, RyoQlQuery};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Lowering environment used by [`JudgeFake::contract`].
pub(crate) struct ContractLowerEnv;

impl LowerEnv for ContractLowerEnv {
    type Compare = CompareService<NoopInstruments>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<NoopInstruments>;
    type Passes = PassesService<NoopInstruments>;
    type Partition = PartitionService<NoopInstruments>;
    type Instruments = NoopInstruments;
}

/// Builds a real plan lowering service for contract proofs.
pub(crate) fn real_lower_service() -> LowerService<ContractLowerEnv> {
    LowerService::new(LowerParts {
        compare: CompareService::new(NoopInstruments),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: OperatorCatalogService::new(NoopInstruments),
        passes: PassesService::new(NoopInstruments),
        partition: PartitionService::new(NoopInstruments),
        instruments: NoopInstruments,
    })
}

/// Builds a checked query referencing `kind = "function_item"` for judge contract proofs.
pub(crate) fn sample_checked_query() -> CheckedQuery {
    let text = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ))
    .expect("contract query parses");
    real_check_service()
        .check(QueryRequest {
            text,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("contract query passes check")
}

/// Captured invocation handed to [`JudgeFake::judge`].
pub(crate) struct ObservedJudge {
    /// The checked query passed to `judge`.
    checked: CheckedQuery,
    /// The kind vocabularies passed to `judge`.
    kinds: KindVocabularies,
}

impl ObservedJudge {
    /// Borrows the captured checked query.
    pub(crate) const fn checked(&self) -> &CheckedQuery {
        &self.checked
    }

    /// Borrows the captured kind vocabularies.
    pub(crate) const fn kinds(&self) -> &KindVocabularies {
        &self.kinds
    }
}

/// Scripted fake together with a handle for inspecting observed `judge` calls.
pub(crate) struct ScriptedJudge {
    /// The `JudgePort` fake instance.
    fake: JudgeFake,
    /// Recorded `judge` invocations in call order.
    observed: Arc<Mutex<Vec<ObservedJudge>>>,
}

impl ScriptedJudge {
    /// Extracts the `JudgeFake` instance.
    pub(crate) fn into_fake(self) -> JudgeFake {
        self.fake
    }

    /// Clones the handle for reading observed `judge` calls.
    pub(crate) fn observed(&self) -> Arc<Mutex<Vec<ObservedJudge>>> {
        Arc::clone(&self.observed)
    }
}

/// Behaviour mode of [`JudgeFake`].
enum Mode {
    /// Delegates to an in-memory plan lowering service for port contract proofs.
    Real(LowerService<ContractLowerEnv>),
    /// Replays scripted responses and records observed inputs.
    Scripted {
        /// Shared cross-port call log.
        log: Option<CallLog>,
        /// FIFO judge results.
        answers: Mutex<VecDeque<Result<JudgedQuery, PlanError>>>,
        /// Captured invocations handed to `judge`.
        observed: Arc<Mutex<Vec<ObservedJudge>>>,
    },
}

/// What the core's tests stand in for `judge` with.
pub struct JudgeFake {
    /// Selected execution mode.
    mode: Mode,
}

impl JudgeFake {
    /// Builds a fake that satisfies the full `JudgePort` contract.
    pub(crate) fn contract() -> Self {
        Self {
            mode: Mode::Real(real_lower_service()),
        }
    }

    /// Builds a scripted fake for use-case tests.
    pub(crate) fn scripted(
        log: Option<CallLog>,
        answers: Vec<Result<JudgedQuery, PlanError>>,
    ) -> ScriptedJudge {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let fake = Self {
            mode: Mode::Scripted {
                log,
                answers: Mutex::new(answers.into()),
                observed: Arc::clone(&observed),
            },
        };
        ScriptedJudge { fake, observed }
    }
}

impl JudgePort for JudgeFake {
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        match &self.mode {
            Mode::Real(service) => service.judge(checked, kinds),
            Mode::Scripted {
                log,
                answers,
                observed,
            } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Judge);
                }
                observed
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(ObservedJudge {
                        checked: checked.clone(),
                        kinds: kinds.clone(),
                    });
                answers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front()
                    .unwrap_or(Err(PlanError::MissingEmit))
            }
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
