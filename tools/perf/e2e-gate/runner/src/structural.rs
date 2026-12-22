//! Exercise parser through publication with a registered production provider.
use super::*;
use ryo_engine::pack_compile::{
    self, interface::PackCompileServicePort as _, schema::BoundCandidate,
};
use ryo_engine::shared_flow::{
    self,
    interface::SharedFlowServicePort as _,
    interface::{Disposition, PolicyServicePort},
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::{
    numbered::interface::NumberedServicePort as _,
    syntax_stream::interface::SyntaxStreamServicePort,
};
use ryo_plan::pattern_plan::{self, interface::PatternPlanServicePort as _, types::PolicyRequest};
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::{pattern, query_tokens};
use std::cell::Cell;

struct Filter<'a>(&'a Cell<usize>);
impl PolicyServicePort for Filter<'_> {
    type Facts = usize;
    fn prepare(&self, source: ByteSlice<'_>) -> usize {
        self.0.set(self.0.get() + 1);
        <&[u8]>::from(source).len()
    }
    fn decide(&self, size: &usize, request: &PolicyRequest, hit: BoundCandidate) -> Disposition {
        assert_eq!(request.name.as_ref(), "except");
        assert!(hit.end as usize <= *size);
        if request.argument.as_ref() == "omit" {
            Disposition::Suppress
        } else {
            Disposition::Publish
        }
    }
}

#[test]
fn registered_stream_to_structural_publication() {
    let registry = LanguageRegistrations::instrumented(InstrumentsOff);
    let _registered = registry
        .with_connections(|wiring| -> Result<_, FixedNamesError> {
            let kit = InstrumentsOff;
            let words = wiring.dictionaries().clone();
            let lookup = TreesServicePort::lookup(wiring.trees()).clone();
            let cells = wiring.cells();
            let terms = wiring.terms();
            let selected = ryo_language::factory::new(
                kit,
                move || ProjectDependencies {
                    files: files::factory::new(kit),
                    context: project_context::factory::new(kit),
                },
                move |observer: InstrumentsOff| {
                    let reads = element_reads::factory::new(observer);
                    let syms = symbol_table::factory::new(terms.clone(), observer);
                    let index = keys::factory::new(observer);
                    TextRoles {
                        dictionaries: words.clone(),
                        lookup: lookup.clone(),
                        cells: cells.clone(),
                        source: (),
                        diagnostics: (),
                        relations: ExpansionRoles {
                            elements: reads.clone(),
                            decoded: decoded::factory::new(observer),
                            symbols: syms.clone(),
                            names: names::factory::new(syms.clone(), observer),
                            builders: builders::factory::new(observer, reads.clone(), syms),
                            expansion_marks: expansion_marks::factory::new(observer, reads),
                            shapes: shapes::factory::new(observer, index.clone()),
                            index,
                        },
                    }
                },
            );
            let connection = ryo_rust::factory::new(
                selected,
                wiring.dictionaries().clone(),
                wiring.cells(),
                wiring.catalog(),
                wiring.description(),
                &wiring.registrar(),
            )?;
            let worker = connection
                .as_ref()
                .walk
                .try_worker()
                .expect("registered worker");
            verify(worker, connection.as_ref().identity.name.clone());
            Ok(vec![connection])
        })
        .expect("registered");
}

fn verify(worker: impl SyntaxStreamServicePort, language: LanguageName) {
    let kit = InstrumentsOff;
    let grammar = worker.grammar();
    let vocab = KindVocabulary {
        language,
        kinds: grammar
            .kinds
            .0
            .iter()
            .map(|kind| KindWord::from(<&str>::from(*kind).to_owned()))
            .collect(),
        fields: grammar
            .fields
            .0
            .iter()
            .map(|field| FieldWord::from(<&str>::from(*field).to_owned()))
            .collect(),
        fixed: Vec::new(),
    };
    let planner = pattern_plan::factory::new(
        pattern::factory::new(query_tokens::factory::new(kit), Default::default(), kit),
        kit,
    );
    let plans=[
            r#"match n: "fn" { "param-list": "param-list" {count(params: param) > 1} }; emit n suppress except(keep);"#,
            r#"match n: "bin-expr" where n.op = "plus"; emit n suppress except(keep);"#,
            r#"match n: token "ident" where n.text = "add"; emit n;"#,
            r#"match n: "bin-expr" where n.op = "plus"; emit n suppress except(omit);"#,
        ].map(|source|planner.lower(source.into(),&vocab,grammar.node_kinds).expect(source));
    let pack = pack_compile::factory::new(kit)
        .compile(&plans)
        .expect("valid pack");
    let calls = Cell::new(0);
    let executor = shared_flow::factory::new(
        worker,
        Filter(&calls),
        ryo_engine::anchor_match::factory::new(kit),
        kit,
    );
    assert!(
        executor
            .execute(&pack, b"fn f() {}".as_slice().into())
            .expect("valid source")
            .is_empty()
    );
    assert_eq!(calls.get(), 0);
    let text = "fn add(a:i32,b:i32)->i32{a+b}";
    let output = executor
        .execute(&pack, text.as_bytes().into())
        .expect("valid source");
    let spans: Vec<_> = output
        .iter()
        .map(|hit| (hit.rule, &text[hit.start as usize..hit.end as usize]))
        .collect();
    assert_eq!(spans, [(0, text), (1, "a+b"), (2, "add")]);
    assert_eq!(calls.get(), 1);

    let malformed = executor.execute(&pack, b"fn broken(a:i32,b:i32){a+b".as_slice().into());
    assert!(matches!(
        malformed,
        Err(ryo_language::connection::errors::WalkError::Library)
    ));
    assert_eq!(calls.get(), 1);
}
