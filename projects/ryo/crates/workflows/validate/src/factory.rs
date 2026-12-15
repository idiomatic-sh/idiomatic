//! Bind caller-selected query services and the worker recorder for validation.
use crate::inbound::use_cases::validate;
use crate::inbound::use_cases::validate::interface::ValidateUseCase;
use core::fmt::Debug;
use instrumentation::Instruments;
use ryo_language::LanguagePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_ryoql::Check;

/// Validate with the selected checker, planner and language provider.
///
/// The implementation and its constructor are private.
///
/// ```compile_fail,E0603
/// use ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl;
/// ```
#[must_use = "run the constructed validator"]
pub fn new<I>(
    check: impl Check,
    lower: impl LowerServicePort,
    language: impl LanguagePort<Instruments = I>,
    kit: I,
) -> impl ValidateUseCase + Debug
where
    I: Instruments,
{
    let checker = crate::outbound::check::adapters::ryoql::factory::new(check, kit.clone());
    let judge = crate::outbound::judge::adapters::plan::factory::new(
        move |checked, kinds| lower.judge(checked, kinds),
        kit.clone(),
    );
    let languages = crate::domain::validation_languages::factory::new(language, kit.clone());
    validate::factory::new(checker, judge, languages, kit)
}
