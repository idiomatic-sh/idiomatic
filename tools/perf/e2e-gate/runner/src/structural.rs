//! Exercise parser through publication with a registered production provider.
use super::*;
use ryo_engine::pack_compile::{self, interface::PackCompileServicePort as _};
use ryo_engine::shared_flow::{self, interface::SharedFlowServicePort as _};

use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::{
    policy::interface::PolicyServicePort, syntax_stream::interface::SyntaxStreamServicePort,
};
use ryo_plan::pattern_plan::{self, interface::PatternPlanServicePort as _};
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::{pattern, query_tokens};

fn register<K: Instruments>(
    kit: K,
) -> Result<
    (
        Arc<impl NumberedServicePort<Worker: SyntaxStreamServicePort + PolicyServicePort>>,
        LanguageName,
    ),
    String,
> {
    let mut selected_walk = None;
    let registry = LanguageRegistrations::instrumented(kit);
    let _registered = registry
        .with_connections(|wiring| -> Result<_, FixedNamesError> {
            let kit = wiring.kit().clone();
            let words = wiring.dictionaries().clone();
            let lookup = TreesServicePort::lookup(wiring.trees()).clone();
            let cells = wiring.cells();
            let terms = wiring.terms();
            let selected = ryo_language::factory::new(
                kit.clone(),
                move || ProjectDependencies {
                    files: files::factory::new(kit.clone()),
                    context: project_context::factory::new(kit.clone()),
                },
                move |observer: K| {
                    let reads = element_reads::factory::new(observer.clone());
                    let syms = symbol_table::factory::new(terms.clone(), observer.clone());
                    let index = keys::factory::new(observer.clone());
                    TextRoles {
                        dictionaries: words.clone(),
                        lookup: lookup.clone(),
                        cells: cells.clone(),
                        source: (),
                        diagnostics: (),
                        relations: ExpansionRoles {
                            elements: reads.clone(),
                            decoded: decoded::factory::new(observer.clone()),
                            symbols: syms.clone(),
                            names: names::factory::new(syms.clone(), observer.clone()),
                            builders: builders::factory::new(observer.clone(), reads.clone(), syms),
                            expansion_marks: expansion_marks::factory::new(observer.clone(), reads),
                            shapes: shapes::factory::new(observer.clone(), index.clone()),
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
            selected_walk = Some((
                connection.as_ref().walk.clone(),
                connection.as_ref().identity.name.clone(),
            ));
            Ok(vec![connection])
        })
        .map_err(|error| format!("register Rust {error:?}"))?;
    selected_walk.ok_or_else(|| "Rust registration missing".to_owned())
}

fn vocabulary(worker: &impl SyntaxStreamServicePort, language: LanguageName) -> KindVocabulary {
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
    vocab
}

pub(super) fn run<K: Instruments>(
    cli: &Cli,
    request: &QueryRequest,
    kit: K,
) -> Result<NativeBatch, String> {
    let (walk, language) = register(kit.clone())?;
    let Corpus::Disk(CorpusListing::Listed(paths)) = &request.corpus else {
        return Err("Rust requires listed inputs".into());
    };
    let mut paths: Vec<_> = paths.0.iter().map(AsRef::as_ref).collect();
    if !request.files.is_empty() {
        paths.retain(|path| {
            request
                .beside
                .iter()
                .any(|source| source.path.as_ref() == *path)
        });
    }
    if cli.workers == 0 {
        return Err("workers must be positive".into());
    }
    let workers = cli.workers.min(paths.len().max(1));
    let pack = cli.rust_pack.as_deref().ok_or("missing --rust-pack")?;
    let overrides = cli
        .request_json
        .as_ref()
        .map(|path| -> Result<BenchRequestJson, String> {
            serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())
        })
        .transpose()?;
    let mut library = pattern::types::PatternLibrary::default();
    for (name, path) in module_paths(
        pack,
        overrides.as_ref().and_then(|r| r.query_modules.as_ref()),
        Some("rust/clippy"),
    )? {
        let file = pack.join(path);
        library.0.insert(
            name.into(),
            fs::read_to_string(&file)
                .map_err(|err| format!("{} {err}", file.display()))?
                .into(),
        );
    }
    let start = Instant::now();
    let cpu = ProcessTime::now();
    let worker = walk.try_worker().map_err(|e| format!("{e:?}"))?;
    let vocab = vocabulary(&worker, language);
    let planner = pattern_plan::factory::new(
        pattern::factory::new(
            query_tokens::factory::new(kit.clone()),
            library,
            kit.clone(),
        ),
        kit.clone(),
    );
    let mut owners = Vec::new();
    let mut plans = Vec::new();
    for (rule, query) in &request.rules {
        let text = <&str>::from(query.query.root_text());
        plans.push(
            planner
                .lower(text.into(), &vocab, worker.grammar().node_kinds)
                .map_err(|err| format!("{rule}: {err:?}"))?,
        );
        owners.push(rule.to_string());
    }
    let program = pack_compile::factory::new(kit.clone())
        .compile(&plans)
        .map_err(|err| format!("compile {err:?}"))?;
    let execute = |files: &[&str]| -> Result<(Vec<CanonicalFinding>, usize), String> {
        let worker = walk.try_worker().map_err(|e| format!("{e:?}"))?;
        let executor = shared_flow::factory::new(
            &worker,
            &worker,
            ryo_engine::anchor_match::factory::new(
                ryo_engine::anchor_match::concepts::transitions::factory::new(kit.clone()),
                kit.clone(),
            ),
            kit.clone(),
        );
        let mut findings = Vec::new();
        let mut refused = 0;
        for &file in files {
            let disk;
            let bytes = if let Some(edited) = request
                .beside
                .iter()
                .find(|source| source.path.as_ref() == file)
            {
                edited.text.0.as_bytes()
            } else {
                disk = fs::read(request.root.join(file)).map_err(|e| format!("{file}: {e}"))?;
                &disk
            };
            let hits = match executor.execute(&program, file.into(), bytes.into()) {
                Ok(hits) => hits,
                Err(ryo_language::connection::errors::WalkError::Rejected) => {
                    refused += 1;
                    continue;
                }
                Err(error) => return Err(format!("{file}: {error:?}")),
            };
            for hit in hits {
                findings.push(CanonicalFinding {
                    rule: owners[hit.rule].clone(),
                    file: file.to_owned(),
                    start: hit.start,
                    end: hit.end,
                });
            }
        }
        Ok((findings, refused))
    };
    let (findings, refused) = if workers == 1 {
        execute(&paths)?
    } else {
        std::thread::scope(|scope| -> Result<_, String> {
            let jobs: Vec<_> = (0..workers)
                .map(|i| {
                    let files = &paths[i * paths.len() / workers..(i + 1) * paths.len() / workers];
                    let task = &execute;
                    scope.spawn(move || task(files))
                })
                .collect();
            let mut rows = Vec::new();
            let mut refused = 0;
            for job in jobs {
                let (hits, count) = job.join().map_err(|_| "worker panic")??;
                rows.extend(hits);
                refused += count;
            }
            Ok((rows, refused))
        })?
    };
    Ok(NativeBatch {
        workers,
        files: paths.len(),
        refused,
        findings,
        wall_ms: start.elapsed().as_secs_f64() * 1000.,
        cpu_ms: cpu.elapsed().as_secs_f64() * 1000.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ryo_language::author::types::ByteSlice;
    use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
    use ryo_language::walk::concepts::syntax_stream::schema::{Disposition, SuppressionRequest};
    use std::cell::Cell;

    struct Filter<'a>(&'a Cell<usize>);
    impl PolicyServicePort for Filter<'_> {
        type Facts = usize;
        fn prepare(
            &self,
            source: ByteSlice<'_>,
            _annotations: &[ScopedAnnotation],
            facts: &mut usize,
        ) {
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
        let kit = ExclusiveProfiler::default();
        let (walk, language) = register(kit.clone()).unwrap();
        let worker = walk.try_worker().unwrap();
        let vocab = vocabulary(&worker, language);
        check_cases(&worker, &vocab, kit);
        verify(worker, vocab);
    }

    fn verify(worker: impl SyntaxStreamServicePort + PolicyServicePort, vocab: KindVocabulary) {
        let kit = InstrumentsOff;
        let grammar = worker.grammar();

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
            ryo_engine::anchor_match::factory::new(
                ryo_engine::anchor_match::concepts::transitions::factory::new(kit.clone()),
                kit,
            ),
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
            Err(ryo_language::connection::errors::WalkError::Rejected)
        ));
        assert_eq!(calls.get(), 1);

        let native = shared_flow::factory::new(
            &worker,
            &worker,
            ryo_engine::anchor_match::factory::new(
                ryo_engine::anchor_match::concepts::transitions::factory::new(kit.clone()),
                kit,
            ),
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
        kit: ExclusiveProfiler,
    ) {
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../../../projects/ryo/crates/languages/adapters/rust/benchmarks/linters/clippy",
        );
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
            pattern::factory::new(
                query_tokens::factory::new(kit.clone()),
                library,
                kit.clone(),
            ),
            kit.clone(),
        );
        let grammar = worker.grammar();
        let mut plans = Vec::new();
        let mut owners = Vec::new();
        let mut failures = Vec::new();
        for name in &rules {
            let query =
                fs::read_to_string(pack.join("rules").join(name).join("query.ryoql")).unwrap();
            match planner.lower(query.as_str().into(), vocab, grammar.node_kinds) {
                Ok(plan) => {
                    owners.push(name);
                    plans.push(plan);
                }
                Err(error) => failures.push(format!("{name}: {error:?}")),
            }
        }
        let program = pack_compile::factory::new(kit.clone())
            .compile(&plans)
            .expect("valid pack");
        let executor = shared_flow::factory::new(
            worker,
            worker,
            ryo_engine::anchor_match::factory::new(
                ryo_engine::anchor_match::concepts::transitions::factory::new(kit.clone()),
                kit.clone(),
            ),
            kit.clone(),
        );
        // Registration may intern grammar names. Capture a baseline after compilation.
        let before = kit.snapshot().unwrap();
        executor
            .execute(&program, "empty.rs".into(), b"".as_slice().into())
            .unwrap();
        let empty = kit.snapshot().unwrap();
        assert_eq!(
            empty.stages["shared_flow_ms"].calls,
            before.stages["shared_flow_ms"].calls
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
        for (rule, text, expected) in [
            (
                "manual_range_patterns",
                "fn f(x:i32){match x { (1) | (2) | (3) => (), _ => () }}",
                vec!["(1) | (2) | (3)"],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { 0.1f32 as f64 } else { 0.1 as f64 }}",
                vec![],
            ),
            (
                "self_assignment",
                "fn f(){obj\x0B.field = obj.field;}",
                vec!["obj\x0B.field = obj.field"],
            ),
            (
                "impossible_comparisons",
                "fn f(x:f32){let _=x + 0.1f32 < 1.0 && x + 0.1 > 2.0;}",
                vec!["x + 0.1f32 < 1.0 && x + 0.1 > 2.0"],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { 0.1f32 } else { 0.1 }}",
                vec!["{ 0.1f32 }"],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { 1u8 } else { 1u16 }}",
                vec![],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { stringify!(1u8) } else { stringify!(1u16) }}",
                vec![],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { stringify!(1) } else { stringify!(0x1) }}",
                vec![],
            ),
            (
                "impossible_comparisons",
                "fn f(x:f32){let _=x <= 0.1 && x >= 0.1f32;}",
                vec![],
            ),
            (
                "impossible_comparisons",
                "fn f(x:f32){let _=x < 0.1f32 && x >= 0.1;}",
                vec!["x < 0.1f32 && x >= 0.1"],
            ),
            (
                "four_forward_slashes",
                "fn f() {} //// trailing\nfn g() {}",
                vec![],
            ),
            (
                "four_forward_slashes",
                "//// detached\n\n//// attached\nfn g() {}",
                vec!["//// detached\n\n//// attached\n"],
            ),
            (
                "impossible_comparisons",
                "fn f(x:f32){let _=x >= 0.1f32 && x <= 0.1;}",
                vec![],
            ),
            (
                "four_forward_slashes",
                "//// hi\n#[allow(clippy::four_forward_slashes)]\nfn a(){}",
                vec![],
            ),
            (
                "four_forward_slashes",
                "//// hi\n\n//// hi\nfn a(){}",
                vec!["//// hi\n\n//// hi\n"],
            ),
            ("four_forward_slashes", "//// macro\ncall!();", vec![]),
            (
                "empty_line_after_outer_attr",
                "#[must_use]\n\n#[repr(C)]\n#[derive(Clone)]\nstruct S;",
                vec!["#[must_use]\n"],
            ),
            (
                "single_element_loop",
                r#"fn f(){ for x in [1] { let _ = "break"; /*continue*/ use_it(x); } }"#,
                vec![r#"for x in [1] { let _ = "break"; /*continue*/ use_it(x); }"#],
            ),
            (
                "empty_loop",
                "#[doc = \"panic_handler\"] fn f(){loop {}}",
                vec!["loop {}"],
            ),
            (
                "too_many_arguments",
                "#[doc = \"fn wrong()\"] pub(crate) unsafe fn f(a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8,h:u8) {}",
                vec!["pub(crate) unsafe fn f(a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8,h:u8)"],
            ),
            (
                "impossible_comparisons",
                "fn f(x:f64){let _=x < 2.0 && x > 1f64;}",
                vec![],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { // note\n 1 } else { // note\n 1 }}",
                vec!["{ // note\n 1 }"],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { // one\n 1 } else { // two\n 1 }}",
                vec![],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { -x // one\n } else { -x // two\n }}",
                vec!["{ -x // one\n }"],
            ),
            (
                "if_same_then_else",
                "fn f(){if a { 1 } else if b && let Some(_) = o { 1 }}",
                vec![],
            ),
            (
                "empty_line_after_doc_comments",
                "/// Docs\n\nmod m {\n#[test]\nfn t(){}\n}",
                vec!["/// Docs\n"],
            ),
            (
                "empty_line_after_outer_attr",
                "#[cold]\n\nmod m {\n#[derive(Clone)]\nstruct S;\n}",
                vec!["#[cold]\n"],
            ),
            (
                "four_forward_slashes",
                "// ordinary\nfn f(){\n//// body\n}",
                vec![],
            ),
            (
                "four_forward_slashes",
                "//// a\n\nfn a(){}\n    //// b\n    //// c\n\nfn b(){}",
                vec!["//// a\n\n", "    //// b\n    //// c\n\n"],
            ),
        ] {
            let hits = executor
                .execute(&program, "src/lib.rs".into(), text.as_bytes().into())
                .unwrap();
            let actual = hits
                .iter()
                .filter(|hit| owners[hit.rule] == rule)
                .map(|hit| &text[hit.start as usize..hit.end as usize])
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{rule} {text}");
        }
        let after = kit.snapshot().unwrap();
        assert!(after.stages["shared_flow_ms"].calls > 0);
        assert_eq!(after.stages["pack_compile_ms"].calls, 1);
        for (point, metric) in &after.points {
            if point.contains("symbols.intern")
                || point.contains("encode-row")
                || point.contains("encode_row")
                || point.starts_with("operators.")
                || point.starts_with("execute.rule.")
            {
                assert_eq!(
                    metric.calls,
                    before.points.get(point).map_or(0, |total| total.calls),
                    "{point} called during matching"
                );
            }
        }
    }
    #[test]
    fn syntax_refusals_are_file_local_in_native_and_mixed_passes() {
        let root = tempfile::tempdir().unwrap();
        let adapters = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../projects/ryo/crates/languages/adapters");
        fs::write(root.path().join("a.rs"), "fn broken(").unwrap();
        fs::write(root.path().join("b.rs"), "fn f(){x=x;}").unwrap();
        fs::write(root.path().join("c.py"), "x = 1\n").unwrap();
        let inventory = root.path().join("files.txt");
        fs::write(&inventory, "a.rs\nb.rs\nc.py\n").unwrap();
        for mode in ["rust", "mixed-single", "mixed-batch"] {
            let mut cli = parse_cli(&[
                "--mode".into(),
                mode.into(),
                "--repo-root".into(),
                root.path().display().to_string(),
                "--rust-pack".into(),
                adapters
                    .join("rust/benchmarks/linters/clippy")
                    .display()
                    .to_string(),
                "--python-pack".into(),
                adapters
                    .join("python/benchmarks/linters/ruff")
                    .display()
                    .to_string(),
                "--workers".into(),
                if mode == "mixed-batch" { "2" } else { "1" }.into(),
            ])
            .unwrap();
            if mode != "rust" {
                cli.files_list = Some(inventory.clone());
            }
            cli.exclude_rules.insert("empty_loop".to_owned());
            let (rust, mut rules, mut files) = build_rust_request(&cli, &[]).unwrap();
            assert_eq!((rules, files), (69, 2));
            assert!(!rust.rules.keys().any(|id| id.to_string() == "empty_loop"));
            let mut requests = Vec::new();
            if mode != "rust" {
                let (python, count, paths, _) = build_python_request(&cli, &[]).unwrap();
                assert_eq!(paths, 1);
                rules += count;
                files += paths;
                requests.push(python);
            }
            requests.push(rust);
            let dump = root.path().join("findings.jsonl");
            let meta = PassMeta {
                pass_name: mode,
                rules_loaded: rules,
                files_listed: files,
                dump_jsonl: Some(&dump),
                dump_unsorted_jsonl: None,
                dump_dedup_jsonl: None,
            };
            let report = run_cli_pass(&meta, &cli, &cli.py_target, requests, None, false).unwrap();
            assert_eq!(report.refused_error, None, "{mode}");
            assert_eq!(
                (report.tally_refused_files, report.tally_refused),
                (1, 1),
                "{mode}"
            );
            assert!(
                fs::read_to_string(dump)
                    .unwrap()
                    .contains("self_assignment"),
                "{mode}"
            );
        }
    }
}
