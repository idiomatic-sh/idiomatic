//! External contract suite proving first-class fluent `ryo::query::select` + `ryo::query`
//! ergonomics and 100% public-API opacity (zero internal crate imports).

#[cfg(feature = "instrumentation")]
use instrumentation::Off;
use ryo::query::select::{
    Arm, BoundBranch, BoundSelector, Branch, Cond, CountBound, CountPred, CountSelector,
    CrossSelector, EmitValue, Expr, Flow, FlowOperator, FlowStep, KeyPair, Kinds, MatchKey,
    MatchKeySide, NodeVar, PropRef, Property, Query, Selector, SpanPoint, SyntaxProperty, ValueMod,
    WindowSeries, WrapperStep,
};
use ryo::query::{
    ByteOffset, ByteSpan, Cache, CacheOutcome, Client, DiskFile, Error, Field, FieldName,
    FieldNumber, FieldText, FieldValue, FileBytes, FileCount, FileExecutable, FileMeta, FilePath,
    FileReadability, Files, LanguageSet, ModulePath, Program, QueryResult, RejectedFile, Report,
    Rule, RuleCount, RuleId, Settings, SourceFile, Span, Stats, StreamItem, StreamReport, Workers,
};
#[cfg(feature = "instrumentation")]
use ryo::query::{DispatchCount, Instrumented, NodeCount};
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;

/// Compile-time witness proving callers can constrain generic helpers using only `ryo::query` traits.
fn witness_public_client_bounds<'a, L: LanguageSet + 'a>(
    settings: Settings,
    languages: L,
) -> impl Client + 'a {
    ryo::factory::new(settings, languages)
}

/// Compile-time witness proving `C: Client + 'static` yields owned `'static + Send + Sync` programs
/// storable alongside `C` in a map or `Arc<C::Program>` with zero `unsafe`.
struct CachedClientWitness<C: Client + 'static> {
    client: C,
    programs: HashMap<u64, C::Program>,
}

fn assert_owned_send_sync<T: Send + Sync + 'static>(_: &T) {}

impl<C: Client + 'static> CachedClientWitness<C> {
    fn compile_into_cache(
        &mut self,
        digest: u64,
        rules: Vec<Rule>,
    ) -> Result<Arc<C::Program>, Error> {
        let program = self.client.compile(rules)?;
        assert_owned_send_sync(&program);
        let shared = Arc::new(self.client.compile(Vec::new()).unwrap_or(program));
        assert_owned_send_sync(&shared);
        let cached = self.client.compile(Vec::new());
        if let Ok(prog) = cached {
            drop(self.programs.insert(digest, prog));
        }
        Ok(shared)
    }
}

/// Compile-time witness proving `Program`, `Report`, `StreamItem`, and `StreamReport` are nameable without internal crates.
fn witness_program_contract<P: Program>(program: &P, files: Files) -> Result<Report, Error> {
    let _stream_sig: fn(&P, Files) -> Result<StreamReport, Error> = |p, f| {
        for item in p.query_stream(f)? {
            if let StreamItem::Done(report) = item? {
                return Ok(report);
            }
        }
        Err(Error::Evaluation)
    };
    program.query(files)
}

#[test]
fn fluent_selector_sdk_covers_all_stages_chaining_modifiers_and_zero_sql_cross_file_ops() {
    let sel = Selector::ast("binary_expr")
        .op("==")
        .op(ValueMod::not_("!="))
        .tag(["=="]);
    let BoundSelector {
        selector: sel,
        var: lhs,
    } = BoundSelector::fresh_var(sel);
    let BoundSelector {
        selector: sel,
        var: rhs,
    } = BoundSelector::fresh_var(sel);

    let left_target = Selector::any()
        .bind(lhs)
        .field("inner")
        .child("ident")
        .text("a")
        .text(ValueMod::not_("z"))
        .starts_with("a")
        .ends_with("a")
        .op("+")
        .fact(SyntaxProperty::StaticName, "a")
        .fact_num(SyntaxProperty::NumericValue, ValueMod::ge(0_i64));
    let right_target = Selector::any().bind(rhs).prop_is(
        Property::Fact(SyntaxProperty::ExpressionKey),
        PropRef::fact(lhs, SyntaxProperty::ExpressionKey),
    );
    let arm = sel
        .has(Branch::field("left", left_target).first())
        .has(Branch::field("right", right_target).last())
        .check(Expr::prop(lhs, Property::Start).lt(Expr::prop(rhs, Property::End)))
        .span(lhs, rhs)
        .suppress_scoped("allow_self_cmp");
    let builder = Query::of(arm)
        .unless(Selector::ast(Kinds::any_of(["binary_expr", "unary_expr"])).op("!="))
        .suppress_scoped("allow_default");
    assert_eq!(builder.clone(), builder);

    let contents_sel = Selector::contents()
        .text("alpha")
        .starts_with("a")
        .ends_with("z")
        .matches("^a")
        .matches(ValueMod::not_("^z"));
    assert_eq!(contents_sel.clone(), contents_sel);

    let line_sel = Selector::line()
        .line_num(1_usize)
        .line_head()
        .matches("TODO")
        .emit_line();
    assert_eq!(line_sel.clone(), line_sel);

    let dir_sel = Selector::glob("**/rules/*/")
        .exclude("vendor/**")
        .has_file("rule.cfg")
        .no_file("cases.cfg");
    assert_eq!(dir_sel.clone(), dir_sel);

    let nav = Selector::ast("ident")
        .field("a")
        .field_kind("c", Kinds::any_of(["ident"]))
        .with_through("paren", "inner")
        .parent("block")
        .prev("stmt")
        .next("stmt")
        .after("stmt")
        .before("stmt")
        .after_same(Property::Text, "ident")
        .before_same(Property::Text, "ident")
        .is_only()
        .child("leaf")
        .contains("leaf")
        .ancestor("module")
        .nearest("block")
        .no(Branch::child(Selector::ast("comment")))
        .count(
            Branch::contains(Selector::ast("stmt")),
            CountBound::more_than(2_usize),
        );
    let BoundSelector {
        selector: nav,
        var: cur_v,
    } = BoundSelector::bind_cursor(nav);
    let nav_builder = Query::all([
        nav.clone()
            .fact_matches(SyntaxProperty::StaticName, "^x")
            .with_field("name", PropRef::text(cur_v))
            .emit(cur_v),
        nav.emit_range(
            cur_v,
            SpanPoint::LineStart(cur_v),
            SpanPoint::NextLine(cur_v),
        ),
    ]);
    assert_eq!(nav_builder.clone(), nav_builder);

    let BoundSelector {
        selector: exports,
        var: exp_name,
    } = BoundSelector::bind_cursor(Selector::ast("export").field("name"));
    let BoundSelector {
        selector: imports,
        var: imp_name,
    } = BoundSelector::bind_cursor(Selector::ast("import").field("name"));

    let unused = CrossSelector::without(
        exports.clone(),
        imports.clone(),
        MatchKey::pair(PropRef::text(exp_name), PropRef::text(imp_name)),
    );
    let matched = CrossSelector::matching(
        exports.clone(),
        imports.clone(),
        MatchKey::same_prop(Property::Text),
    );
    let counted = CountSelector::count_by(exports, PropRef::text(exp_name), CountPred::gt(1_usize))
        .distinct(PropRef::of(NodeVar::root(), Property::File));
    let multi_cross = Query::all([
        Arm::from(Selector::ast("ident")),
        Arm::from(counted),
        Arm::from(
            CrossSelector::matching(
                Selector::ast("export"),
                Selector::ast("import"),
                MatchKey::many([KeyPair::of(
                    MatchKeySide::prop(PropRef::text(NodeVar::root())),
                    MatchKeySide::prop(PropRef::text(NodeVar::root())),
                )]),
            )
            .with_field("symbol", EmitValue::prop(PropRef::text(NodeVar::root()))),
        ),
        Arm::from(unused),
        Arm::from(matched),
    ]);
    assert_eq!(multi_cross.clone(), multi_cross);

    let scoped_var = NodeVar::scoped(1_usize.into(), 3_usize.into());
    let BoundBranch {
        branch: chained_br,
        var: br_var,
    } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")));
    let flow_step = FlowStep::kinds(["call"])
        .at(0_usize)
        .with_op(0_usize, FlowOperator::Assign);
    let _touch = (
        chained_br,
        br_var,
        WrapperStep::field("paren", "inner"),
        Flow::present([flow_step]),
        WindowSeries::start(scoped_var),
        Cond::any_of([[Expr::text_of(scoped_var).starts_with(Expr::text("let"))]]),
    );

    let trio = ryo::languages![1_u8, 2_u16, 3_u32];
    assert_eq!(trio, (1_u8, (2_u16, 3_u32)));

    let settings = Settings {
        workers: Workers(NonZeroUsize::MIN),
        cache: Cache::Off,
    };
    let sample_report = Report {
        results: vec![QueryResult {
            rule: RuleId::from("r0"),
            file: FilePath::from("a.txt"),
            span: Span::Range(ByteSpan {
                start: ByteOffset(0_u32),
                end: ByteOffset(1_u32),
            }),
            fields: vec![Field {
                name: FieldName::from("k"),
                value: FieldValue::Text(FieldText::from("v")),
            }],
        }],
        rejected_files: vec![RejectedFile {
            path: FilePath::from("bad.txt"),
            spans: Vec::new(),
        }],
        diagnostics: Vec::new(),
        stats: Stats {
            files_evaluated: FileCount::from(2_usize),
            files_replayed: FileCount::from(0_usize),
            evaluated_files: vec![FilePath::from("a.txt"), FilePath::from("bad.txt")],
            replayed_files: Vec::new(),
            unreadable_files: Vec::new(),
            cache: CacheOutcome::Disabled,
            rules_compiled: RuleCount::from(1_usize),
            #[cfg(feature = "instrumentation")]
            nodes_visited: NodeCount::from(0_usize),
            #[cfg(feature = "instrumentation")]
            anchor_dispatches: DispatchCount::from(0_usize),
        },
    };
    let sample_rule = Rule {
        id: RuleId::from("r0"),
        query: Query::of(Selector::ast("ident")),
    };
    let sample_files = Files::Memory(vec![SourceFile {
        path: FilePath::from("a.txt"),
        bytes: FileBytes::from(b"x".as_slice()),
        meta: FileMeta {
            executable: FileExecutable::Standard,
            readable: FileReadability::Readable,
            module: ModulePath::from("pkg.a"),
        },
    }]);
    let _disk_sample = Files::Disk {
        root: PathBuf::from("."),
        files: vec![DiskFile::from("a.txt")],
        overrides: Vec::new(),
    };
    assert_eq!(sample_report.stats.files_evaluated, FileCount(2_usize));
    assert_eq!(sample_rule.id, RuleId::from("r0"));
    assert_eq!(Error::InvalidPath, Error::InvalidPath);
    let fake_client = witness_public_client_bounds(settings.clone(), FakeCheck);
    assert_owned_send_sync(&fake_client);
    let fake_program = fake_client
        .compile(vec![sample_rule.clone()])
        .expect("fake compile");
    assert_owned_send_sync(&fake_program);
    drop(fake_client);
    assert_eq!(
        witness_program_contract(&fake_program, sample_files.clone()),
        Err(Error::EmptyFiles)
    );
    let mut cached = CachedClientWitness {
        client: witness_public_client_bounds(settings, FakeCheck),
        programs: HashMap::new(),
    };
    let shared_prog = cached
        .compile_into_cache(7_u64, vec![sample_rule])
        .expect("compile into cache");
    assert_eq!(
        witness_program_contract(shared_prog.as_ref(), sample_files),
        Err(Error::EmptyFiles)
    );
    #[cfg(feature = "instrumentation")]
    {
        let wrapped = Instrumented {
            languages: FakeCheck,
            instruments: Off,
        };
        let _ = wrapped.languages;
    }
}

struct FakeCheck;
impl LanguageSet for FakeCheck {
    fn build_client<'a>(self, _settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        FakeClient
    }
}

struct FakeClient;
impl Client for FakeClient {
    type Program = FakeProgram;

    fn compile(&self, _rules: Vec<Rule>) -> Result<Self::Program, Error> {
        Ok(FakeProgram)
    }
}

struct FakeProgram;
impl Program for FakeProgram {
    fn query(&self, _files: Files) -> Result<Report, Error> {
        Err(Error::EmptyFiles)
    }

    fn query_stream(
        &self,
        _files: Files,
    ) -> Result<impl Iterator<Item = Result<StreamItem, Error>> + '_, Error> {
        Ok(std::iter::empty())
    }

    #[cfg(feature = "instrumentation")]
    fn query_profiled(&self, _files: Files) -> Result<Report, Error> {
        Err(Error::EmptyFiles)
    }

    #[cfg(feature = "instrumentation")]
    fn query_stream_profiled(
        &self,
        _files: Files,
    ) -> Result<impl Iterator<Item = Result<StreamItem, Error>> + '_, Error> {
        Ok(std::iter::empty())
    }
}

#[test]
fn query_value_types_support_ergonomic_from_conversions() {
    assert_eq!(
        FilePath::from("src/lib.rs"),
        FilePath(Arc::from("src/lib.rs"))
    );
    assert_eq!(
        FilePath::from(String::from("src/main.rs")),
        FilePath(Arc::from("src/main.rs"))
    );
    assert_eq!(
        FilePath::from(Arc::<str>::from("src/mod.rs")),
        FilePath(Arc::from("src/mod.rs"))
    );
    assert_eq!(
        FileBytes::from(b"abc".as_slice()),
        FileBytes(b"abc".to_vec())
    );
    assert_eq!(FileBytes::from(b"xyz".to_vec()), FileBytes(b"xyz".to_vec()));
    assert_eq!(ByteOffset::from(42_u32), ByteOffset(42_u32));
    assert_eq!(FieldName::from("target"), FieldName(String::from("target")));
    assert_eq!(
        FieldName::from(String::from("owner")),
        FieldName(String::from("owner"))
    );
    assert_eq!(FieldText::from("val"), FieldText(String::from("val")));
    assert_eq!(
        FieldText::from(String::from("other")),
        FieldText(String::from("other"))
    );
    assert_eq!(FieldNumber::from(-7_i64), FieldNumber(-7_i64));
    assert_eq!(FileCount::from(3_usize), FileCount(3_usize));
    let all_properties: [SyntaxProperty; 41] = SyntaxProperty::ALL;
    assert_eq!(all_properties.len(), 41_usize);
    assert_eq!(all_properties[0], SyntaxProperty::ExpressionKey);
    assert_eq!(all_properties[40], SyntaxProperty::ConstantKey);
    let mut unique = all_properties.to_vec();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 41_usize);
}
