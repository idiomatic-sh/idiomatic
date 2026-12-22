//! Exercise parser through publication with a registered production provider.
use super::*;
use ryo_engine::pack_compile::{self, interface::PackCompileServicePort as _};
use ryo_engine::shared_flow::{self, interface::SharedFlowServicePort as _};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::{
    numbered::interface::NumberedServicePort as _,
    policy::interface::PolicyServicePort,
    syntax_stream::interface::SyntaxStreamServicePort,
    syntax_stream::schema::{Disposition, SuppressionRequest},
};
use ryo_plan::pattern_plan::{self, interface::PatternPlanServicePort as _};
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::{pattern, query_tokens};
use std::cell::Cell;

struct Filter<'a>(&'a Cell<usize>);
impl PolicyServicePort for Filter<'_> {
    type Facts = usize;
    fn prepare(&self, source: ByteSlice<'_>, facts: &mut usize) {
        self.0.set(self.0.get() + 1);
        *facts = <&[u8]>::from(source).len();
    }
    fn decide(&self, size: &usize, request: SuppressionRequest<'_>) -> Disposition {
        assert_eq!(request.kind, ryo_language::SuppressionKind::Attributes);
        assert!(u32::from(request.span.end) as usize <= *size);
        if <&str>::from(request.argument) == "omit" {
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

fn verify(worker: impl SyntaxStreamServicePort + PolicyServicePort, language: LanguageName) {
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
    check_cases(&worker, &vocab);
    let planner = pattern_plan::factory::new(
        pattern::factory::new(query_tokens::factory::new(kit), Default::default(), kit),
        kit,
    );
    let plans=[
            r#"match n: "fn" { "param-list": "param-list" {count(params: param) > 1} }; emit n suppress attributes(keep);"#,
            r#"match n: "bin-expr" where n.op = "plus"; emit n suppress attributes(keep);"#,
            r#"match n: token "ident" where n.text = "add"; emit n;"#,
            r#"match n: "bin-expr" where n.op = "plus"; emit n suppress attributes(omit);"#,
        ].map(|source|planner.lower(source.into(),&vocab,grammar.node_kinds).expect(source));
    let pack = pack_compile::factory::new(kit)
        .compile(&plans)
        .expect("valid pack");
    let calls = Cell::new(0);
    let filter = Filter(&calls);
    let executor = shared_flow::factory::new(
        &worker,
        &filter,
        ryo_engine::anchor_match::factory::new(kit),
        kit,
    );
    assert!(
        executor
            .execute(&pack, "src/lib.rs".into(), b"fn f() {}".as_slice().into())
            .expect("valid source")
            .is_empty()
    );
    assert_eq!(calls.get(), 0);
    let text = "fn add(a:i32,b:i32)->i32{a+b}";
    let output = executor
        .execute(&pack, "src/lib.rs".into(), text.as_bytes().into())
        .expect("valid source");
    let spans: Vec<_> = output
        .iter()
        .map(|hit| (hit.rule, &text[hit.start as usize..hit.end as usize]))
        .collect();
    assert_eq!(spans, [(0, text), (1, "a+b"), (2, "add")]);
    assert_eq!(calls.get(), 1);

    let malformed = executor.execute(
        &pack,
        "src/lib.rs".into(),
        b"fn broken(a:i32,b:i32){a+b".as_slice().into(),
    );
    assert!(matches!(
        malformed,
        Err(ryo_language::connection::errors::WalkError::Library)
    ));
    assert_eq!(calls.get(), 1);

    let native = shared_flow::factory::new(
        &worker,
        &worker,
        ryo_engine::anchor_match::factory::new(kit),
        kit,
    );
    let lower = |source: &str| {
        planner
            .lower(source.into(), &vocab, grammar.node_kinds)
            .expect(source)
    };
    let compiler = pack_compile::factory::new(kit);
    for rule in [
        r#"match x: "fn" {next "fn"}; emit x;"#,
        r#"match x: "fn" {prev "fn"}; emit x;"#,
    ] {
        let alone = compiler.compile(&[lower(rule)]).unwrap();
        let mixed = compiler
            .compile(&[lower(rule), lower(r#"match y: token ident; emit y;"#)])
            .unwrap();
        let source = b"fn a(){}fn b(){} fn c(){}".as_slice();
        let single = native
            .execute(&alone, "src/lib.rs".into(), source.into())
            .unwrap();
        assert_eq!(single.len(), 1);
        let packed = native
            .execute(&mixed, "src/lib.rs".into(), source.into())
            .unwrap();
        assert!(packed.iter().any(|hit| hit.rule == 1));
        assert_eq!(
            single,
            packed
                .into_iter()
                .filter(|hit| hit.rule == 0)
                .collect::<Vec<_>>()
        );
    }
    let facts=compiler.compile(&[
        lower(r#"match x: literal where x.numeric_radix = 16 and x.numeric_value = 15 and x.numeric_width = 8; emit x suppress attributes("tool::sample");"#),
        lower(r#"match x: literal where x.string_decoded = "hello"; emit x;"#),
        lower(r#"match x: attr where x.decoration_target = "allow"; emit x;"#),
        lower(r#"match x: "bin-expr" {lhs: a: _, rhs: b: _} where a.expression_key = b.expression_key and a.expression_pure = 1; emit x;"#),
    ]).unwrap();
    let source = r###"#![allow(tool::sample)]
    fn a(){let x=0xf_u8;}
    #[warn(tool::sample)]
    fn b(){let x=0xf_u8;let t="#[allow(tool::sample)]";let s=r"hello"; x=(x);}
    // #[allow(tool::sample)]
    "###;
    let hits = native
        .execute(&facts, "src/lib.rs".into(), source.as_bytes().into())
        .unwrap();
    assert_eq!(
        hits.iter()
            .map(|hit| &source[hit.start as usize..hit.end as usize])
            .collect::<Vec<_>>(),
        ["0xf_u8", r#"r"hello""#, "#![allow(tool::sample)]", "x=(x)"]
    );
    assert_eq!(hits[0].start as usize, source.rfind("0xf_u8").unwrap());
}

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Example>,
}

#[derive(Deserialize)]
struct Example {
    name: String,
    files: BTreeMap<String, String>,
    expected: Vec<Expected>,
}

#[derive(Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Expected {
    file: String,
    start: u32,
    end: u32,
}

fn check_cases(
    worker: &(impl SyntaxStreamServicePort + PolicyServicePort),
    vocab: &KindVocabulary,
) {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../projects/ryo/crates/languages/adapters/rust/benchmarks/linters/clippy");
    let kit = InstrumentsOff;
    let rules = discover_rule_names(&pack).unwrap();
    assert_eq!(rules.len(), 70);
    let mut library = pattern::types::PatternLibrary::default();
    for entry in fs::read_dir(pack.join("fragments")).unwrap() {
        let file = entry.unwrap().path();
        let key = format!(
            "rust/clippy/{}",
            file.file_stem().unwrap().to_str().unwrap()
        );
        library
            .0
            .insert(key.into(), fs::read_to_string(&file).unwrap().into());
    }
    let planner = pattern_plan::factory::new(
        pattern::factory::new(query_tokens::factory::new(kit), library, kit),
        kit,
    );
    let grammar = worker.grammar();
    let mut plans = Vec::new();
    let mut owners = Vec::new();
    let mut failures = Vec::new();
    for name in &rules {
        let query = fs::read_to_string(pack.join("rules").join(name).join("query.ryoql")).unwrap();
        match planner.lower(query.as_str().into(), vocab, grammar.node_kinds) {
            Ok(plan) => {
                owners.push(name);
                plans.push(plan);
            }
            Err(error) => failures.push(format!("{name}: {error:?}")),
        }
    }
    let program = pack_compile::factory::new(kit)
        .compile(&plans)
        .expect("valid pack");
    let executor = shared_flow::factory::new(
        worker,
        worker,
        ryo_engine::anchor_match::factory::new(kit),
        kit,
    );
    let mut total = 0;
    let mut passed = 0;
    for name in &rules {
        let tests: Cases = toml::from_str(
            &fs::read_to_string(pack.join("rules").join(name).join("cases.toml")).unwrap(),
        )
        .unwrap();
        for mut case in tests.cases {
            total += 1;
            if !owners.contains(&name) {
                continue;
            }
            let mut actual = Vec::new();
            for (file, source) in case.files {
                let hits = executor
                    .execute(&program, file.as_str().into(), source.as_bytes().into())
                    .unwrap_or_else(|err| panic!("{name}/{}: {err:?}", case.name));
                for hit in hits {
                    if owners[hit.rule] == name {
                        actual.push(Expected {
                            file: file.clone(),
                            start: hit.start,
                            end: hit.end,
                        });
                    }
                }
            }
            actual.sort();
            case.expected.sort();
            if actual == case.expected {
                passed += 1;
            } else {
                failures.push(format!(
                    "{name}/{}: {actual:?} expected {:?}",
                    case.name, case.expected
                ));
            }
        }
    }
    for failure in failures {
        eprintln!("{failure}");
    }
    eprintln!("{passed}/{total} cases passed");
    assert_eq!((passed, total), (1015, 1015));
}
