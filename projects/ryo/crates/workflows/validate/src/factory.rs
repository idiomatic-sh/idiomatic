//! Bind caller-selected query services and the worker recorder for validation.
use crate::inbound::use_cases::validate;
use crate::inbound::use_cases::validate::interface::ValidateUseCase;
use core::fmt::Debug;
use instrumentation::Instruments;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_ryoql::check::interface::CheckServicePort;
use std::sync::Arc;

/// Validate with the selected checker, planner and language provider.
///
/// The implementation and its constructor are private.
///
/// ```compile_fail,E0603
/// use ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl;
/// ```
#[must_use = "run the constructed validator"]
pub fn new<I>(
    check: impl CheckServicePort,
    lower: impl LowerServicePort,
    language: impl LanguagePortServicePort<Instruments = I>,
    kit: I,
) -> impl ValidateUseCase + Debug
where
    I: Instruments,
{
    let check = Arc::new(check);
    let check_run = Arc::clone(&check);
    let check_summary = Arc::clone(&check);
    let checker = crate::outbound::check::adapters::ryoql::factory::new(
        move |request| check_run.check(request),
        move |checked| check_summary.summary(checked),
        move |checked, word| check.locate(checked, word),
        kit.clone(),
    );
    let judge = crate::outbound::judge::adapters::plan::factory::new(
        move |checked, kinds| lower.judge(checked, kinds),
        kit.clone(),
    );
    let languages = crate::domain::validation_languages::factory::new(language, kit.clone());
    validate::factory::new(checker, judge, languages, kit)
}
