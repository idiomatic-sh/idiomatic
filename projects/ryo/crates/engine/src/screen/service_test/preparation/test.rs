//! Record the preparation order for one claimed syntax tree.
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compile::interface::CompileServicePort;
use crate::screen::concepts::compile::types::{
    CompileInput, CompileState, CompileTarget, NodeWitness, RootCertificate, ScopeTag,
    WitnessProgram,
};
use crate::screen::concepts::exact::interface::ExactServicePort;
use crate::screen::concepts::roots::interface::RootsServicePort;
use crate::screen::concepts::roots::types::AdmittedBinding;
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use crate::screen::concepts::word_patterns::types::{
    CompiledOutcome, CompiledPattern, PatternKey, PatternText,
};
use crate::screen::concepts::{compact, compile, cost, roots};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use crate::selection::interface::SelectionServicePort as _;
use crate::selection::types::WitnessRunInputs;
use instrumentation::Off;
use ryo_operators::compare::types::Function;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::types::Programs;
use ryo_relations::DescriptionService;
use ryo_relations::catalog::types::Relation;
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
    fn compile(&self, key: &PatternKey) -> CompiledPattern {
        self.0
            .lock()
            .expect("record pattern")
            .push(Event::Pattern(key.clone()));
        CompiledPattern {
            outcome: CompiledOutcome::Refused,
        }
    }
}

struct Certificates<'a, T>(&'a Mutex<Vec<Event>>, T);
impl<T: RootsServicePort> RootsServicePort for Certificates<'_, T> {
    fn finalize(&self, certificates: &mut Vec<RootCertificate>) {
        self.0
            .lock()
            .expect("record certificates")
            .push(Event::Finalize);
        self.1.finalize(certificates);
    }
}

struct Observed<'a, T>(&'a Mutex<Vec<Event>>, T);
impl<T> CompileServicePort for Observed<'_, T>
where
    T: CompileServicePort<Analysis: ExactServicePort>,
{
    type Analysis = T::Analysis;
    fn is_provider_filled_for_file(&self, relation: Relation) -> Presence {
        self.1.is_provider_filled_for_file(relation)
    }
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        self.1
            .derive_binding_requirements(programs, requirements, bound, admitted, target)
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
        DescriptionService,
        Off,
    );
    let screen = crate::screen::factory::new(
        cost::factory::new(compact::factory::new(Off), Count::from, Off),
        ryo_symbols::factory::new(Off),
        crate::factory::new(Off).clauses(),
        crate::factory::new(WitnessRunInputs {
            guards: crate::factory::new(Off).probe(),
            instruments: Off,
        })
        .witness_run(),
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
