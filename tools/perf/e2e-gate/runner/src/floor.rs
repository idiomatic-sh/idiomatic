//! Single-worker lower bounds over the same preloaded corpus. Each pass starts
//! from source. A screen admits a file for a rule if a required kind occurs.
//! With no rule map, benchmark one presence predicate per native syntax kind.
use crate::{gate, load_files_list, walk_matching_files};
use cpu_time::ProcessTime;
use oxc_allocator::Allocator;
use oxc_ast::{AstKind, AstType};
use oxc_ast_visit::Visit;
use oxc_parser::{ParseOptions, Parser};
use oxc_span::{GetSpan, SourceType};
use ra_ap_parser::{Edition, LexedStr, StrStep, SyntaxKind, TopEntryPoint};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{AnyNodeRef, NodeKind, PySourceType, PythonVersion};
use ruff_text_size::Ranged;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
enum Kind {
    Rust(SyntaxKind),
    Python(NodeKind),
    Script(AstType),
}

impl Kind {
    fn name(self) -> String {
        match self {
            Self::Rust(k) => format!("{k:?}"),
            Self::Python(k) => format!("{k:?}"),
            Self::Script(k) => format!("{k:?}"),
        }
    }
}

#[derive(Default)]
struct Tree {
    kinds: Vec<Kind>,
    spans: Vec<(u32, u32)>,
    parents: Vec<Option<usize>>,
    parent: Option<usize>,
    unbalanced: bool,
}

impl Tree {
    fn push(&mut self, kind: Kind, start: u32, end: u32) {
        self.parents.push(self.parent);
        self.parent = Some(self.kinds.len());
        self.kinds.push(kind);
        self.spans.push((start, end));
    }

    fn pop(&mut self) {
        if let Some(index) = self.parent {
            self.parent = self.parents[index];
        } else {
            self.unbalanced = true;
        }
    }
}

impl<'a> SourceOrderVisitor<'a> for Tree {
    fn enter_node(&mut self, node: AnyNodeRef<'a>) -> TraversalSignal {
        self.push(
            Kind::Python(node.kind()),
            node.start().into(),
            node.end().into(),
        );
        TraversalSignal::Traverse
    }

    fn leave_node(&mut self, _: AnyNodeRef<'a>) {
        self.pop();
    }
}

impl<'a> Visit<'a> for Tree {
    fn enter_node(&mut self, node: AstKind<'a>) {
        let span = node.span();
        self.push(Kind::Script(node.ty()), span.start, span.end);
    }

    fn leave_node(&mut self, _: AstKind<'a>) {
        self.pop();
    }
}

fn parse(path: &Path, source: &str, project: bool, target: PythonVersion) -> Result<Tree, String> {
    let mut tree = Tree::default();
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("rs") => {
            // Stream the same parser events as RustPassesReader.stream_file.
            // No ra_ap_syntax::Parse is created, so no ParseNodeDropper
            // can charge a later phase for this file's tree.
            let text = source.strip_prefix('\u{feff}').unwrap_or(source);
            let lexed = LexedStr::new(Edition::CURRENT, text);
            let output = TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT));
            if project {
                let mut offset = source.len() - text.len();
                let complete = lexed.intersperse_trivia(&output, &mut |event| match event {
                    StrStep::Enter { kind } => {
                        let start = if tree.parent.is_none() { 0 } else { offset };
                        tree.push(Kind::Rust(kind), start as u32, 0);
                    }
                    StrStep::Token { text, .. } => offset += text.len(),
                    StrStep::Exit => {
                        if let Some(index) = tree.parent {
                            tree.spans[index].1 = offset as u32;
                        }
                        tree.pop();
                    }
                    StrStep::Error { .. } => {}
                });
                if !complete || offset != source.len() {
                    return Err(format!(
                        "incomplete Rust parser events for {}",
                        path.display()
                    ));
                }
            }
            black_box(output);
        }
        Some("py" | "pyi") => {
            let options = ruff_python_parser::ParseOptions::from(PySourceType::from(path))
                .with_target_version(target);
            let parsed = ruff_python_parser::parse_unchecked(source, options);
            if project {
                tree.visit_mod(parsed.syntax());
            }
            black_box(parsed);
        }
        _ => {
            let dialect = SourceType::from_path(path).map_err(|e| e.to_string())?;
            let dialect = if dialect.is_typescript() {
                dialect
            } else {
                dialect.with_jsx(true)
            };
            let arena = Allocator::default();
            let parsed = Parser::new(&arena, source, dialect)
                .with_options(ParseOptions {
                    preserve_parens: false,
                    ..ParseOptions::default()
                })
                .parse();
            if project {
                tree.visit_program(&parsed.program);
            }
            black_box(parsed);
        }
    }
    if tree.unbalanced || tree.parent.is_some() {
        return Err(format!("unbalanced parser events for {}", path.display()));
    }
    Ok(tree)
}

type Screens = BTreeMap<String, BTreeSet<String>>;

// Resolve debug names once per distinct native kind, outside the clocks.
// Reuse the same rule indices and match buffer for every file.
struct Screen {
    rules: Vec<String>,
    by_kind: HashMap<Kind, Vec<usize>>,
    matches: Vec<bool>,
}

impl Screen {
    fn resolve(kinds: HashSet<Kind>, screens: Option<&Screens>) -> Self {
        let mut rules: Vec<_> = screens
            .into_iter()
            .flat_map(BTreeMap::keys)
            .cloned()
            .collect();
        let mut by_kind = HashMap::new();
        for kind in kinds {
            let name = kind.name();
            let indices = if let Some(screens) = screens {
                screens
                    .values()
                    .enumerate()
                    .filter_map(|(index, required)| required.contains(&name).then_some(index))
                    .collect()
            } else {
                rules.push(name);
                vec![rules.len() - 1]
            };
            by_kind.insert(kind, indices);
        }
        Self {
            matches: vec![false; rules.len()],
            rules,
            by_kind,
        }
    }

    fn screen(&mut self, tree: &Tree) {
        self.matches.fill(false);
        for kind in &tree.kinds {
            for &index in &self.by_kind[kind] {
                self.matches[index] = true;
            }
        }
        black_box(&self.matches);
    }
}

pub(super) fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut root = None;
    let mut list = None;
    let mut subdir = None;
    let mut oracle = None;
    let mut screens: Option<Screens> = None;
    let mut mode = String::from("mixed");
    let mut py_target = String::from(crate::DEFAULT_PY_TARGET);
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "--repo-root" => root = Some(PathBuf::from(value()?)),
            "--subdir" => subdir = Some(PathBuf::from(value()?)),
            "--files-list" => list = Some(PathBuf::from(value()?)),
            "--mode" => mode = value()?,
            "--py-target" => py_target = value()?,
            "--verify-oracle" => oracle = Some(PathBuf::from(value()?)),
            "--screen-kinds" => {
                let value = value()?;
                let data = fs::read_to_string(&value).map_err(|e| format!("{value}: {e}"))?;
                screens = Some(serde_json::from_str(&data).map_err(|e| format!("{value}: {e}"))?);
            }
            _ => return Err(format!("unknown floor option {flag}")),
        }
    }
    if list.is_some() && subdir.is_some() {
        return Err("--files-list conflicts with --subdir".into());
    }
    let (_, target) = crate::python_target(&py_target)?;
    let root = root.ok_or("missing --repo-root")?;
    let exts: &[&str] = match mode.as_str() {
        "rust" => &["rs"],
        "python" => &["py", "pyi"],
        "typescript" => &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"],
        "mixed" => &[
            "rs", "py", "pyi", "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs",
        ],
        _ => return Err(format!("unsupported floor mode {mode}")),
    };
    let files = match list {
        Some(path) => load_files_list(&root, &path)?,
        None => walk_matching_files(&root, subdir.as_deref(), exts)?,
    };
    if files.is_empty() {
        return Err("empty floor corpus".into());
    }
    let mut sources = Vec::with_capacity(files.len());
    for file in &files {
        let name: &str = file.as_ref();
        if !Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| exts.contains(&ext))
        {
            return Err(format!("unsupported {mode} input {name}"));
        }
        let text = fs::read_to_string(root.join(name)).map_err(|e| format!("{name}: {e}"))?;
        if u32::try_from(text.len()).is_err() {
            return Err(format!("file exceeds 32-bit parser offsets: {name}"));
        }
        sources.push((name, text));
    }
    let mut kinds = HashSet::new();
    for (name, text) in &sources {
        kinds.extend(parse(Path::new(name), text, true, target)?.kinds);
    }
    let mut screen = Screen::resolve(kinds, screens.as_ref());
    let mut admissions = oracle
        .as_ref()
        .map(|_| vec![vec![false; screen.rules.len()]; sources.len()]);
    for (phase, project, screening) in [
        ("parse_only", false, false),
        ("parse_and_tree", true, false),
        ("parse_tree_screen", true, true),
    ] {
        let start = Instant::now();
        let cpu = ProcessTime::now();
        let mut nodes = 0;
        for (index, (name, text)) in sources.iter().enumerate() {
            let tree = parse(Path::new(name), text, project, target)?;
            nodes += tree.kinds.len();
            if screening {
                screen.screen(&tree);
                if let Some(rows) = &mut admissions {
                    rows[index].copy_from_slice(&screen.matches);
                }
            }
            black_box(tree);
        }
        let wall_ms = start.elapsed().as_secs_f64() * 1000.0;
        let cpu_ms = cpu.elapsed().as_secs_f64() * 1000.0;
        let mut summary = serde_json::json!({"phase":phase,"files":sources.len(),"nodes":nodes,"wall_ms":wall_ms,"cpu_ms":cpu_ms});
        if screening && let (Some(path), Some(rows)) = (&oracle, &admissions) {
            let admitted = sources
                .iter()
                .zip(rows)
                .map(|((name, _), row)| {
                    let rules = screen
                        .rules
                        .iter()
                        .zip(row)
                        .filter_map(|(rule, &hit)| hit.then_some(rule.as_str()))
                        .collect();
                    (*name, rules)
                })
                .collect();
            let missed = gate::missed_oracle_findings(path, &admitted)?;
            summary["missed_oracle_findings"] = missed.into();
            println!("{summary}");
            if missed != 0 {
                return Err(format!("screen missed {missed} oracle findings"));
            }
        } else {
            println!("{summary}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{PythonVersion, parse, run};
    use std::{fs, path::Path};

    #[test]
    fn native_trees_record_spans_and_parents_only_after_parse() {
        for (name, input, expected) in [
            ("demo.rs", "fn demo() {}", "FN"),
            ("demo.py", "def demo(): pass", "StmtFunctionDef"),
            ("demo.ts", "function demo() {}", "Function"),
        ] {
            assert!(
                parse(Path::new(name), input, false, PythonVersion::PY310)
                    .unwrap()
                    .kinds
                    .is_empty()
            );
            let tree = parse(Path::new(name), input, true, PythonVersion::PY310).unwrap();
            assert_eq!(tree.parent, None);
            assert!(tree.parents.iter().any(Option::is_some));
            assert_eq!(tree.spans.len(), tree.kinds.len());
            assert!(tree.kinds.iter().any(|k| k.name() == expected), "{name}");
        }
    }

    #[test]
    fn rejects_invalid_floor_options_before_loading_files() {
        assert_eq!(
            run(["--help".into()].into_iter()).unwrap_err(),
            "unknown floor option --help"
        );
        assert!(
            run(["--files-list", "list", "--subdir", "src"]
                .into_iter()
                .map(String::from))
            .unwrap_err()
            .contains("--files-list conflicts with --subdir")
        );
        assert!(
            run(["--py-target", "bogus"].into_iter().map(String::from))
                .unwrap_err()
                .contains("unsupported py-target")
        );
    }

    #[test]
    fn projection_matches_script_options_and_rust_source_offsets() {
        for ext in ["js", "mjs", "cjs", "jsx", "tsx"] {
            let tree = parse(
                Path::new(&format!("x.{ext}")),
                "const x = (<A />);",
                true,
                PythonVersion::PY310,
            )
            .unwrap();
            assert!(tree.kinds.iter().any(|k| k.name() == "JSXElement"));
            assert!(
                !tree
                    .kinds
                    .iter()
                    .any(|k| k.name() == "ParenthesizedExpression")
            );
        }
        let text = "\u{feff}fn demo() {}\n";
        let tree = parse(Path::new("x.rs"), text, true, PythonVersion::PY310).unwrap();
        assert_eq!(tree.spans[0], (0, text.len() as u32));
        let index = tree.kinds.iter().position(|k| k.name() == "FN").unwrap();
        assert_eq!(tree.spans[index], (3, 15));
    }

    #[test]
    fn oracle_rejects_an_absent_kind_or_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("file.rs"), "fn demo() {}").unwrap();
        fs::write(
            root.join("rules.json"),
            r#"{"functions":["FN"],"structs":["STRUCT"]}"#,
        )
        .unwrap();
        let verify = || {
            run([
                "--repo-root".into(),
                root.display().to_string(),
                "--screen-kinds".into(),
                root.join("rules.json").display().to_string(),
                "--verify-oracle".into(),
                root.join("oracle.jsonl").display().to_string(),
            ]
            .into_iter())
        };
        for empty in ["", "  \n\t\n"] {
            fs::write(root.join("oracle.jsonl"), empty).unwrap();
            assert!(verify().unwrap_err().contains("oracle has no findings"));
        }
        for (rule, file, expected) in [
            ("functions", "file.rs", true),
            ("structs", "file.rs", false),
            ("functions", "missing.rs", false),
        ] {
            let finding = serde_json::json!({"file":file,"rule":rule,"start":0,"end":1});
            fs::write(root.join("oracle.jsonl"), format!("  \n{finding}\n\t")).unwrap();
            assert_eq!(verify().is_ok(), expected);
        }
    }
}
