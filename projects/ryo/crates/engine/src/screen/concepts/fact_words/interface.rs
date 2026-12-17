//! Fact-backed predicates and text evaluation using the caller-selected comparator.

use crate::screen::concepts::compile::types::{
    FactScalarTest, FactSlot, PatternSlot, Polarity, ScreenDomain, WitnessProgram,
};
use crate::screen::concepts::probe::types::{CompiledWordMatcher, PatternCheck};
use crate::screen::concepts::witness_run::types::{
    DomainMemoAnswer, FactSlotStatus, NeedMemoAnswer, TagSlotTable, WitnessEvalState,
};
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use crate::screen::concepts::word_patterns::types::PatternMatch;
use crate::screen::interface::ScreenFileServicePort;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;

/// Evaluates the file's cached word columns.
pub trait FactWordsServicePort: Send + Sync {
    /// Recorder for this worker.
    type Recorder: Instruments;
    /// Selected comparator.
    type Patterns: WordPatternsServicePort;
    /// Lend the recorder.
    fn instruments(&self) -> &Self::Recorder;
    /// Lend the comparator.
    fn patterns(&self) -> &Self::Patterns;
    /// File-specific cached evaluation.
    type Session<'a, F>: From<(&'a Self, &'a F)> + FactWordsSessionServicePort
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}
/// Predicate evaluation scoped to one file.
pub trait FactWordsSessionServicePort {
    /// Match compiled word in cache.
    fn match_compiled_word_in_cache(
        &self,
        matcher: CompiledWordMatcher<'_>,
        word: TextId,

        tag_cache: &mut TagSlotTable,
    ) -> PatternMatch;
    /// Probe fact exists.
    fn probe_fact_exists(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,

        eval: &mut WitnessEvalState,
    ) -> FactSlotStatus;
    /// Eval fact column scalar.
    fn eval_fact_column_scalar(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        test: FactScalarTest,
    ) -> NeedMemoAnswer;
    /// Eval fact domain.
    fn eval_fact_domain(
        &self,
        program: &WitnessProgram,
        domain: &ScreenDomain,

        eval: &mut WitnessEvalState,
    ) -> DomainMemoAnswer;
    /// Eval syntax matches.
    fn eval_syntax_matches(
        &self,
        program: &WitnessProgram,
        pattern_slot: PatternSlot,
        polarity: Polarity,

        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer;
    /// Evaluate.
    fn evaluate(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        check: PatternCheck,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer;
}
