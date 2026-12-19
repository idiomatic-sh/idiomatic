//! Record the preparation order for one claimed syntax tree.
use crate::scan::service_test as wiring;
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compile::interface::CompileServicePort;
use crate::screen::concepts::compile::types::{
    CompileInput, CompileState, CompileTarget, NodeWitness, RootCertificate, ScopeTag,
    WitnessProgram,
};
use crate::screen::concepts::compile::types::{PatternSlot, Polarity};
use crate::screen::concepts::exact::interface::{BindingRequirementsServicePort, ExactServicePort};
use crate::screen::concepts::roots::interface::RootsServicePort;
use crate::screen::concepts::roots::types::AdmittedBinding;
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use crate::screen::concepts::word_patterns::types::PatternMatch;
use crate::screen::concepts::word_patterns::types::{
    CompiledOutcome, CompiledPattern, PatternKey, PatternText,
};
use crate::screen::concepts::{compact, compile, cost, roots};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use instrumentation::Off;
use rustc_hash::FxHashSet;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::compare::types::Function;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_operators::prepare::types::StepTest;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
use std::sync::Mutex;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Compile(ScopeTag),
    Pattern(PatternKey),
    Finalize,
}

struct Refusal<'a>(&'a Mutex<Vec<Event>>);
impl WordPatternsServicePort for Refusal<'_> {
    fn test_pattern(&self, _: &CompiledPattern, _: TextBytes<'_>) -> PatternMatch {
        PatternMatch::Unknown
    }
    fn match_bytes_direct(
        &self,
        _: &WitnessProgram,
        _: PatternSlot,
        _: TextBytes<'_>,
        _: Polarity,
    ) -> PatternMatch {
        PatternMatch::Unknown
    }
    fn compile(&self, key: &PatternKey) -> CompiledPattern {
        self.0
            .lock()
            .expect("record pattern")
            .push(Event::Pattern(key.clone()));
        CompiledPattern {
            outcome: CompiledOutcome::Refused,
        }
    }
    fn build_pattern_key(&self, test: &StepTest, symbols: &FrozenDictionary) -> Option<PatternKey> {
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off)
            .build_pattern_key(test, symbols)
    }
    fn push_plain_glob_bytes(&self, raw: TextBytes<'_>, out: &mut Vec<PatternText>) -> Presence {
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off)
            .push_plain_glob_bytes(raw, out)
    }
}

struct Certificates<'a, T>(&'a Mutex<Vec<Event>>, T);
impl<T: RootsServicePort> RootsServicePort for Certificates<'_, T> {
    fn collect_word_intern_bindings(
        &self,
        program: &WitnessProgram,
        bindings: &[AdmittedBinding],
    ) -> FxHashSet<BindingNumber> {
        self.1.collect_word_intern_bindings(program, bindings)
    }
    fn finalize(&self, certificates: &mut Vec<RootCertificate>) {
        self.0
            .lock()
            .expect("record certificates")
            .push(Event::Finalize);
        self.1.finalize(certificates);
    }
}

struct Observed<'a, T>(&'a Mutex<Vec<Event>>, T);
struct ObservedRequirements<'a, T, W>(&'a T, &'a W);
impl<'a, T, W> From<(&'a Observed<'_, T>, &'a W)> for ObservedRequirements<'a, T, W> {
    fn from((owner, classifier): (&'a Observed<'_, T>, &'a W)) -> Self {
        Self(&owner.1, classifier)
    }
}
impl<T, W> BindingRequirementsServicePort for ObservedRequirements<'_, T, W>
where
    T: CompileServicePort<Analysis: ExactServicePort>,
    W: SourceWordsServicePort,
{
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        T::Requirements::from((self.0, self.1)).derive_binding_requirements(
            programs,
            requirements,
            bound,
            admitted,
            target,
        )
    }
}
impl<T> CompileServicePort for Observed<'_, T>
where
    T: CompileServicePort<Analysis: ExactServicePort>,
{
    type Analysis = T::Analysis;
    type Requirements<'a, W>
        = ObservedRequirements<'a, T, W>
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;
    fn is_provider_filled_for_file(&self, relation: Relation) -> Presence {
        self.1.is_provider_filled_for_file(relation)
    }
    fn compile_node(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
    ) -> NodeWitness {
        self.1.compile_node(state, input, node)
    }
    fn compile_witness_roots(
        &self,
        programs: &Programs,
        bound: &BoundPrograms,
        admitted: &[AdmittedBinding],
        target: &CompileTarget,
        scope_tag: ScopeTag,
    ) -> WitnessProgram {
        self.0
            .lock()
            .expect("record compilation")
            .push(Event::Compile(scope_tag));
        self.1
            .compile_witness_roots(programs, bound, admitted, target, scope_tag)
    }
    fn collect_asked_first(
        &self,
        program: &WitnessProgram,
        bound: &BoundPrograms,
        admitted: &[AdmittedBinding],
    ) -> Box<[Relation]> {
        self.1.collect_asked_first(program, bound, admitted)
    }
}

#[test]
fn supplied_preparation_roles_handle_a_refused_pattern() {
    let events = Mutex::new(Vec::new());
    let compiler = compile::factory::new(
        Refusal(&events),
        super::super::catalog_exact(),
        ryo_relations::description::factory::new(Off),
        Off,
    );
    let screen = crate::screen::factory::new(
        cost::factory::new(compact::factory::new(Off), Count::from, Off),
        crate::screen::concepts::clause_binding::factory::new(wiring::dictionaries(Off), Off),
        crate::screen::concepts::clauses::factory::new(Off),
        crate::screen::concepts::witness_run::factory::new(
            crate::screen::concepts::probe::factory::new(Off),
            crate::screen::concepts::fact_words::factory::new(
                crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
                Off,
            ),
            Off,
        ),
        Observed(&events, compiler),
        Certificates(&events, roots::factory::new(Off)),
        Off,
    );
    let (programs, bound, mut words, _) = super::super::parity_programs();
    let screens = super::super::prepare_claimed_screens(
        &screen,
        &programs,
        &bound,
        &[RuleOrdinal::from(1_u32)],
        &mut words,
    );
    assert_eq!(
        *events.lock().expect("events"),
        vec![
            Event::Compile(screens.program.scope_tag),
            Event::Pattern(PatternKey::Bound {
                function: Function::StartsWith,
                literal: PatternText(Box::from("get"))
            }),
            Event::Finalize
        ]
    );
    assert_eq!(
        screens.program.exact.len(),
        0,
        "a refused pattern cannot certify a root"
    );
    assert!(matches!(
        screens.program.patterns.as_slice(),
        [CompiledPattern {
            outcome: CompiledOutcome::Refused
        }]
    ));
}
