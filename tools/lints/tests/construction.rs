//! The resolved construction boundary, independent from spelling-only Tastemaker fixtures.
mod support;
use support::{NativeConsumer, assert_success, cargo, write};

const SERVICES: &str = r#"
#[derive(Clone, Default)] pub struct Answer(pub u8);
pub enum Kind { Rule, Tuple(u8) }
pub struct Unit;
pub trait ServiceInterface { fn answer(&self) -> Answer; }
pub mod adapters {
    #[derive(Default)] pub struct Native;
    #[derive(Clone)] pub struct SharedConnection;
    pub struct TupleConnection(pub u8);
    impl super::ServiceInterface for Native { fn answer(&self) -> super::Answer { super::Answer(7) } }
    impl Native { pub fn new() -> Self { Self } }
}
pub mod factory { pub fn selected() -> impl super::ServiceInterface { super::adapters::Native } }
pub use adapters::Native as Reexported;
pub type Alias = adapters::Native;
pub mod use_cases { pub mod check { pub mod use_case {
    pub struct Checker;
    impl Checker { pub fn new() -> Self { Self } }
    impl crate::ServiceInterface for Checker { fn answer(&self) -> crate::Answer { crate::Answer(9) } }
}}}
pub fn hidden() -> impl ServiceInterface { factory::selected() }
"#;

#[test]
fn resolved_construction_rejects_alias_default_macro_and_intermediate_bypasses() {
    let consumer = NativeConsumer::new("construction");
    write(consumer.root.path(), "foreign/src/lib.rs", SERVICES);
    let cases = [
        (
            "direct factory",
            "fn compose() -> impl foreign::ServiceInterface { foreign::factory::selected() }",
            false,
        ),
        (
            "import alias",
            "use foreign::factory::selected as renamed; fn compose() -> impl foreign::ServiceInterface { renamed() }",
            false,
        ),
        (
            "function reference",
            "fn compose() { let callback = foreign::factory::selected; let _ = callback(); }",
            false,
        ),
        (
            "reexport",
            "fn compose() -> impl foreign::ServiceInterface { foreign::Reexported::new() }",
            false,
        ),
        (
            "type alias",
            "fn compose() -> foreign::Alias { foreign::Alias::new() }",
            false,
        ),
        (
            "inferred Default",
            "fn compose() -> foreign::Alias { Default::default() }",
            false,
        ),
        (
            "inferred Default function reference",
            "fn compose() -> foreign::Alias { let selected: fn() -> foreign::Alias = Default::default; selected() }",
            false,
        ),
        (
            "macro expansion",
            "macro_rules! choose { () => { foreign::factory::selected() } } fn compose() -> impl foreign::ServiceInterface { choose!() }",
            false,
        ),
        (
            "intermediate service",
            "fn compose() -> impl foreign::ServiceInterface { foreign::use_cases::check::use_case::Checker::new() }",
            false,
        ),
        (
            "opaque helper",
            "fn compose() -> impl foreign::ServiceInterface { foreign::hidden() }",
            false,
        ),
        (
            "opaque helper reference",
            "fn compose() { let selected = foreign::hidden; let _ = selected(); }",
            false,
        ),
        (
            "builder bypass",
            "fn build_native() -> impl foreign::ServiceInterface { foreign::factory::selected() } fn compose() -> impl foreign::ServiceInterface { build_native() }",
            false,
        ),
        (
            "nested helper",
            "fn build() { fn hidden() { let _ = foreign::factory::selected(); } hidden(); }",
            false,
        ),
        (
            "same-named provider trait",
            "trait ProviderFamily { fn construct(); } struct Fake; impl ProviderFamily for Fake { fn construct() { let _ = foreign::factory::selected(); } }",
            false,
        ),
        (
            "production closure",
            "fn build() -> impl foreign::ServiceInterface { compose(|| foreign::factory::selected()) } fn compose<S: foreign::ServiceInterface>(factory: impl FnOnce() -> S) -> S { factory() }",
            true,
        ),
        (
            "parts callback fields",
            "struct Parts<F> { factory: F, build: u8 } fn compose<S: foreign::ServiceInterface>(parts: Parts<impl FnOnce(u8) -> S>) -> S { let factory = parts.factory; factory(parts.build) }",
            true,
        ),
        (
            "pure value default",
            "fn compose() -> foreign::Answer { foreign::Answer::default() }",
            true,
        ),
        (
            "pure unit enum value",
            "fn compose() -> foreign::Kind { foreign::Kind::Rule }",
            true,
        ),
        (
            "pure unit struct value",
            "fn compose() -> foreign::Unit { foreign::Unit }",
            true,
        ),
        (
            "pure tuple enum constructor",
            "fn compose() -> foreign::Kind { foreign::Kind::Tuple(3) }",
            true,
        ),
        (
            "unit service constructor",
            "fn compose() -> impl foreign::ServiceInterface { foreign::adapters::Native }",
            false,
        ),
        (
            "reexported unit service constructor",
            "fn compose() -> foreign::Alias { foreign::Reexported }",
            false,
        ),
        (
            "supplied service",
            "fn compose<S: foreign::ServiceInterface>(service: S) -> S { service }",
            true,
        ),
        (
            "checked composition helper",
            "fn helper<S: foreign::ServiceInterface>(service: S) -> impl foreign::ServiceInterface { service } fn compose<S: foreign::ServiceInterface>(service: S) -> impl foreign::ServiceInterface { helper(service) }",
            true,
        ),
        (
            "concrete selection in checked helper",
            "fn helper<S: foreign::ServiceInterface>(_: S) -> impl foreign::ServiceInterface { foreign::factory::selected() } fn compose<S: foreign::ServiceInterface>(service: S) -> impl foreign::ServiceInterface { helper(service) }",
            false,
        ),
        (
            "wrapped service selection",
            "fn compose() -> Box<dyn foreign::ServiceInterface> { Box::new(foreign::Alias::default()) }",
            false,
        ),
        (
            "collection service selection",
            "fn compose() -> Vec<Box<dyn foreign::ServiceInterface>> { vec![Box::new(foreign::Alias::default())] }",
            false,
        ),
        (
            "local lint weakening",
            "#[allow(composition_construction)] fn compose() {}",
            false,
        ),
    ];
    for (name, body, pass) in cases {
        let source =
            format!("#![allow(dead_code)]\nmod commands {{ mod composition {{ {body} }} }}\n");
        let output = consumer.check(&source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.success(), pass, "{name}: {stderr}\n{stdout}");
        if !pass {
            assert!(
                stdout.contains("composition_construction")
                    || stderr.contains("composition_construction"),
                "{name}: wrong refusal: {stderr}\n{stdout}"
            );
        }
    }
}

#[test]
fn only_command_and_entry_compositions_are_roots() {
    let consumer = NativeConsumer::new("construction-roots");
    write(consumer.root.path(), "foreign/src/lib.rs", SERVICES);
    let selection =
        "fn compose() -> impl foreign::ServiceInterface { foreign::factory::selected() }";
    for (name, source, pass) in [
        (
            "crate composition",
            format!("#![allow(dead_code)]\nmod composition {{ {selection} }}\n"),
            true,
        ),
        (
            "hex composition",
            format!(
                "#![allow(dead_code)]\nmod timings {{ mod heap {{ mod composition {{ {selection} }} }} }}\n"
            ),
            true,
        ),
        (
            "command composition",
            format!(
                "#![allow(dead_code)]\nmod commands {{ mod check {{ mod composition {{ {selection} }} }} }}\n"
            ),
            false,
        ),
        (
            "entry composition",
            format!(
                "#![allow(dead_code)]\nmod entries {{ mod check {{ mod composition {{ {selection} }} }} }}\n"
            ),
            false,
        ),
    ] {
        let output = consumer.check(&source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), pass, "{name}: {stderr}");
    }
}

#[test]
fn provider_bootstrap_requires_the_resolved_registration_trait() {
    let consumer = NativeConsumer::new("construction-provider");
    write(consumer.root.path(), "foreign/src/lib.rs", SERVICES);
    write(
        consumer.root.path(),
        "contract/Cargo.toml",
        "[package]\nname='ryo_language'\nversion='0.1.0'\nedition='2024'\n",
    );
    write(
        consumer.root.path(),
        "contract/src/lib.rs",
        "pub mod registration { pub mod types { pub trait ProviderFamily { fn construct(); } } }",
    );
    write(
        consumer.root.path(),
        "consumer/Cargo.toml",
        "[package]\nname='consumer'\nversion='0.1.0'\nedition='2024'\n[dependencies]\nforeign={path='../foreign'}\nryo_language={path='../contract'}\n",
    );
    // Rename the package before compiling, keeping the local consumer lock exact.
    assert_success(
        cargo(consumer.root.path())
            .args(["generate-lockfile", "--offline"])
            .output()
            .unwrap(),
    );
    let source = "mod commands { mod composition { struct Bridged; impl ryo_language::registration::types::ProviderFamily for Bridged { fn construct() { build_bridged(); } } fn build_bridged() { let _ = foreign::factory::selected(); } } }";
    assert_success(consumer.check_tests(source));
    let bypass = source.to_owned()
        + "\nmod other { pub trait ProviderFamily { fn construct(); } }\nmod entries { mod composition { struct Bridged; impl crate::other::ProviderFamily for Bridged { fn construct() { let _ = foreign::factory::selected(); } } } }";
    let output = consumer.check(&bypass);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("composition_construction")
            || String::from_utf8_lossy(&output.stderr).contains("composition_construction")
    );
}

#[test]
fn registered_macro_bootstrap_allows_only_its_direct_local_builder_call() {
    let consumer = NativeConsumer::new("construction-macro");
    write(consumer.root.path(), "foreign/src/lib.rs", SERVICES);
    write(
        consumer.root.path(),
        "consumer/Cargo.toml",
        "[package]\nname='consumer'\nversion='0.1.0'\nedition='2024'\n\
         [lib]\nproc-macro=true\n[dependencies]\nforeign={path='../foreign'}\n",
    );
    assert_success(
        cargo(consumer.root.path())
            .args(["generate-lockfile", "--offline"])
            .output()
            .unwrap(),
    );
    let cases = [
        ("direct bootstrap", "let _ = build();", "", true),
        (
            "factory beside bootstrap",
            "let _ = build(); let _ = foreign::factory::selected();",
            "",
            false,
        ),
        (
            "hidden helper",
            "helper();",
            "fn helper() { let _ = foreign::factory::selected(); }",
            false,
        ),
        (
            "compose cannot bootstrap",
            "compose();",
            "fn compose() { let _ = build(); }",
            false,
        ),
        (
            "indirect builder reference",
            "let factory = build; let _ = factory();",
            "",
            false,
        ),
        (
            "closure cannot bootstrap",
            "let factory = || build(); let _ = factory();",
            "",
            false,
        ),
        (
            "ordinary lookalike",
            "let _ = build();",
            "fn lookalike() { let _ = build(); }",
            false,
        ),
        (
            "different module builder",
            "let _ = nested::build();",
            "mod nested { pub fn build() -> impl foreign::ServiceInterface { foreign::factory::selected() } }",
            false,
        ),
    ];
    for (name, body, helpers, pass) in cases {
        let source = macro_consumer("#[proc_macro] pub", "input", body, helpers);
        assert_macro_result(&consumer, &source, name, pass);
    }
    for (name, registration, argument) in [
        ("not registered", "", "input"),
        (
            "not direct forwarding",
            "#[proc_macro] pub",
            "input.clone()",
        ),
    ] {
        let source = macro_consumer(registration, argument, "let _ = build();", "");
        assert_macro_result(&consumer, &source, name, false);
    }
    let derive = macro_consumer(
        "#[proc_macro_derive(Example)] pub",
        "input",
        "let _ = build();",
        "",
    );
    assert_macro_result(&consumer, &derive, "derive registration", true);
    let attribute = "#[proc_macro_attribute] pub fn edge(attribute: proc_macro::TokenStream, input: proc_macro::TokenStream) -> proc_macro::TokenStream { composition::edge(attribute, input) } mod composition { fn build() { let _ = foreign::factory::selected(); } pub fn edge(_: proc_macro::TokenStream, input: proc_macro::TokenStream) -> proc_macro::TokenStream { build(); input } }";
    assert_macro_result(&consumer, attribute, "attribute registration", true);
    let reordered = attribute.replace(
        "composition::edge(attribute, input)",
        "composition::edge(input, attribute)",
    );
    assert_macro_result(&consumer, &reordered, "reordered forwarding", false);
}

fn macro_consumer(registration: &str, argument: &str, body: &str, helpers: &str) -> String {
    format!(
        "#![allow(dead_code)]\n{registration} fn edge(input: proc_macro::TokenStream) -> proc_macro::TokenStream {{ composition::edge({argument}) }}\n\
         mod composition {{ fn build() -> impl foreign::ServiceInterface {{ foreign::factory::selected() }}\n\
         pub fn edge(input: proc_macro::TokenStream) -> proc_macro::TokenStream {{ {body} input }} {helpers} }}"
    )
}

fn assert_macro_result(consumer: &NativeConsumer, source: &str, name: &str, pass: bool) {
    let output = consumer.check(source);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.success(), pass, "{name}: {stdout}\n{stderr}");
    if !pass {
        assert!(
            stdout.contains("composition_construction")
                || stderr.contains("composition_construction"),
            "{name}: wrong refusal: {stdout}\n{stderr}"
        );
    }
}

#[test]
fn resources_reserve_selection_for_the_top_level_build() {
    let consumer = NativeConsumer::new("resource-construction");
    write(
        consumer.root.path(),
        "foreign/src/lib.rs",
        &format!(
            "{SERVICES}\n{}",
            r#"
pub trait Open { fn open(&self) -> adapters::Native; }
impl Open for Shared { fn open(&self) -> adapters::Native { adapters::Native } }
pub trait QueryServicePort {}
impl QueryServicePort for adapters::Native {}
pub fn opaque() -> impl QueryServicePort { adapters::Native }
pub struct Wrapped<T>(pub T);
pub struct Shared(pub adapters::Native);
impl Shared {
    pub fn read(&self) -> adapters::Native { adapters::Native }
}
pub trait RunUseCase {}
pub struct SqliteRun;
impl RunUseCase for SqliteRun {}
impl SqliteRun { pub fn open() -> Self { Self } }
pub struct Selector;
impl Selector {
    pub fn choose(&self) -> impl QueryServicePort { adapters::Native }
}
"#
        ),
    );
    for (name, choice, pass) in [
        (
            "production path",
            "crate::resources::query::run::composition::build(foreign::SqliteRun)",
            true,
        ),
        (
            "direct operation factory",
            "crate::resources::query::run::factory::new(foreign::SqliteRun)",
            false,
        ),
        (
            "renamed operation factory",
            "{ use crate::resources::query::run::factory::new as make; make(foreign::SqliteRun) }",
            false,
        ),
        (
            "aliased operation module",
            "{ use crate::resources::query::run as q; q::factory::new(foreign::SqliteRun) }",
            false,
        ),
        (
            "second constructor",
            "crate::resources::query::run::composition::compose(unrelated)",
            false,
        ),
        ("runner", "crate::resources::factory::new()", true),
    ] {
        let source = format!(
            r"#![allow(dead_code)]
            mod resources {{
                pub mod factory {{ pub fn new() {{}} }}
                pub mod query {{ pub mod run {{
                    pub mod command {{}}
                    pub mod factory {{ pub fn new(op: impl foreign::RunUseCase) -> impl foreign::RunUseCase {{ op }} }}
                    pub mod composition {{
                        pub fn build(op: impl foreign::RunUseCase) -> impl foreign::RunUseCase {{ super::factory::new(op) }}
                        pub fn compose(bind: fn()) {{ bind() }}
                    }}
                }} }}
            }}
            mod factory {{ fn unrelated() {{}} pub fn new() {{ let _ = {choice}; }} }}"
        );
        let output = consumer.check(&source);
        assert_eq!(output.status.success(), pass, "{name}: {output:?}");
        if !pass {
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("composition_construction")
                    || String::from_utf8_lossy(&output.stderr).contains("composition_construction"),
                "{name}: {output:?}"
            );
        }
    }
    for (name, body, pass) in [
        (
            "no operation input",
            "pub(crate) fn build() { super::factory::new() }",
            false,
        ),
        (
            "top-level selector",
            "pub(crate) fn build() -> impl foreign::ServiceInterface { foreign::factory::selected() }",
            false,
        ),
        (
            "only forwards",
            "fn helper<T>(x: T) -> T { x } fn compose<T>(x: T) -> T { helper(x) }",
            true,
        ),
        (
            "parts and wrappers retain supplied values",
            "struct Parts<T> { dep: T } fn assemble(dep: impl foreign::QueryServicePort) { let _ = Parts { dep: foreign::Wrapped(dep) }; }",
            true,
        ),
        (
            "renamed method returns an adapter",
            "fn compose(c: foreign::Shared) { let _ = c.read(); }",
            false,
        ),
        (
            "borrowed connection handle",
            "fn compose(c: super::connections::Shared) { let _ = c.read(); }",
            true,
        ),
        (
            "method creates a new connection",
            "fn compose(c: super::connections::Shared) { let _ = c.replace(); }",
            false,
        ),
        (
            "aliased tuple adapter",
            "use foreign::adapters::TupleConnection as Wrap; fn prepare() { let _ = Wrap(4); }",
            false,
        ),
        (
            "trait method returns a new adapter",
            "use foreign::Open as _; fn prepare(c: foreign::Shared) { let _ = c.open(); }",
            false,
        ),
        (
            "local trait declaration without default body",
            "trait Open { fn open(&self) -> foreign::adapters::Native; } fn prepare(c: impl Open) { let _ = c.open(); }",
            false,
        ),
        (
            "use case unit constructor",
            "fn prepare() -> foreign::SqliteRun { foreign::SqliteRun }",
            false,
        ),
        (
            "retain supplied adapter through clone",
            "fn prepare(c: foreign::adapters::SharedConnection) { let _ = c.clone(); }",
            true,
        ),
        (
            "concrete use case replacement",
            "fn prepare(_: impl foreign::RunUseCase) -> foreign::SqliteRun { foreign::SqliteRun::open() }",
            false,
        ),
        (
            "concrete service carried in a record",
            "struct Parts { dep: foreign::adapters::Native } fn prepare(dep: foreign::adapters::Native) { let _ = Parts { dep }; }",
            true,
        ),
        (
            "concrete service chosen in a record",
            "struct Parts<T> { dep: T } fn prepare() { let _ = Parts { dep: foreign::adapters::Native }; }",
            false,
        ),
        (
            "opaque use case replacement",
            "fn prepare(_: impl foreign::RunUseCase) -> impl foreign::RunUseCase { foreign::SqliteRun::open() }",
            false,
        ),
        (
            "supplied use case",
            "fn prepare(op: impl foreign::RunUseCase) -> impl foreign::RunUseCase { op }",
            true,
        ),
        (
            "old builder prefix",
            "fn build_other() { let _ = foreign::factory::selected(); }",
            false,
        ),
        (
            "renamed alias",
            "use foreign::factory::selected as alias; fn choose() { let _ = alias(); }",
            false,
        ),
        (
            "method named build",
            "struct Other; impl Other { fn build(&self) { let _ = foreign::factory::selected(); } }",
            false,
        ),
        (
            "hidden method",
            "struct Other; impl Other { fn choose(&self) { let _ = foreign::factory::selected(); } } fn compose() { Other.choose(); }",
            false,
        ),
        (
            "external opaque helper",
            "fn compose() { let _ = foreign::opaque(); }",
            false,
        ),
        (
            "external function value",
            "fn compose() { let selector = foreign::opaque; let _ = selector(); }",
            false,
        ),
        (
            "nested composition",
            "mod composition { fn choose() { let _ = foreign::factory::selected(); } }",
            false,
        ),
        (
            "foreign selector",
            "fn compose(s: foreign::Selector) { let _ = s.choose(); }",
            false,
        ),
        (
            "nested builder",
            "mod nested { fn build() { let _ = foreign::factory::selected(); } }",
            false,
        ),
        (
            "macro selection",
            "macro_rules! selected { () => { foreign::factory::selected() } } fn compose() { let _ = selected!(); }",
            false,
        ),
    ] {
        let source = format!(
            "#![allow(dead_code)]\nmod resources {{ mod query {{ mod run {{
                mod entry {{}}
                mod factory {{ pub fn new() {{}} }}
                mod connections {{
                    pub struct Shared(pub foreign::adapters::SharedConnection);
                    impl Shared {{
                        pub fn read(&self) -> foreign::adapters::SharedConnection {{ self.0.clone() }}
                        pub fn replace(&self) -> foreign::adapters::SharedConnection {{ foreign::adapters::SharedConnection }}
                    }}
                }}
                mod composition {{ {body} }} }} }} }}"
        );
        let output = consumer.check(&source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.success(), pass, "{name}: {stderr}\n{stdout}");
        if !pass {
            assert!(
                stdout.contains("composition_construction")
                    || stderr.contains("composition_construction"),
                "{name}: {stderr}\n{stdout}"
            );
        }
    }
}

#[test]
fn edge_operation_builds_only_forward_to_the_adjacent_factory() {
    let consumer = NativeConsumer::new("edge-operation");
    let direct = "super::factory::new(op, settings, output)";
    for (name, role, body, outside, pass) in [
        ("ordered CLI arguments", "command", direct, "", true),
        ("ordered SDK arguments", "entry", direct, "", true),
        (
            "resolved local factory alias",
            "command",
            "forward(op, settings, output)",
            "",
            true,
        ),
        (
            "other operation",
            "entry",
            "crate::resources::query::other::factory::new(op, settings, output)",
            "",
            false,
        ),
        (
            "same named unrelated factory",
            "entry",
            "crate::unrelated::factory::new(op, settings, output)",
            "",
            false,
        ),
        (
            "replacement",
            "command",
            "super::factory::new(0, settings, output)",
            "",
            false,
        ),
        (
            "swapped",
            "entry",
            "super::factory::new(op, output, settings)",
            "",
            false,
        ),
        (
            "duplicated",
            "entry",
            "super::factory::new(op, settings, settings)",
            "",
            false,
        ),
        (
            "rebound",
            "command",
            "let op = 0; super::factory::new(op, settings, output)",
            "",
            false,
        ),
        (
            "function value",
            "command",
            "let make = super::factory::new; make(op, settings, output)",
            "",
            false,
        ),
        (
            "dispatcher",
            "command",
            direct,
            "mod commands { pub fn run() { crate::resources::query::run::factory::new(1,2,3); } }",
            false,
        ),
        (
            "escaped function",
            "entry",
            direct,
            "mod entries { pub const F: fn(u8,u8,u8) = crate::resources::query::run::factory::new; }",
            false,
        ),
        (
            "macro",
            "entry",
            direct,
            "macro_rules! bypass { () => { crate::resources::query::run::factory::new(1,2,3) }; } fn run() { bypass!() }",
            false,
        ),
        (
            "test-shaped production module",
            "command",
            direct,
            "mod command_test { fn run() { crate::resources::query::run::factory::new(1,2,3); } }",
            false,
        ),
        (
            "unit tests",
            "entry",
            direct,
            "#[cfg(test)] mod tests { fn subject() { crate::resources::query::run::factory::new(1,2,3) } #[test] fn runs() { subject() } }",
            true,
        ),
        (
            "unrelated resource",
            "workflow",
            "crate::unrelated::factory::new(0,0,0)",
            "fn run() { crate::resources::query::run::factory::new(1,2,3) }",
            true,
        ),
    ] {
        let source = format!(
            r"#![allow(dead_code, unused_imports, unused_variables)]
            mod unrelated {{ pub mod factory {{ pub fn new(_:u8,_:u8,_:u8) {{}} }} }}
            mod resources {{ pub mod query {{
                pub mod other {{ pub mod entry {{}} pub mod factory {{ pub fn new(_:u8,_:u8,_:u8) {{}} }} }}
                pub mod run {{
                    pub mod {role} {{}}
                    pub mod factory {{ pub fn new(_:u8,_:u8,_:u8) {{}} }}
                    pub mod composition {{
                        use super::factory::new as forward;
                        pub(crate) fn build(op:u8,settings:u8,output:u8) {{ {body} }}
                    }}
                }}
            }} }}
            {outside}"
        );
        let output = if outside.contains("#[cfg(test)]") {
            consumer.check_tests(&source)
        } else {
            consumer.check(&source)
        };
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), pass, "{name}: {stderr}");
        if !pass {
            assert!(
                stderr.contains("composition_construction")
                    || String::from_utf8_lossy(&output.stdout).contains("composition_construction"),
                "{name}: {stderr}"
            );
        }
    }
}

#[test]
fn missing_or_aliased_factory_cannot_opt_out_of_strict_resource_enforcement() {
    let consumer = NativeConsumer::new("resource-no-opt-out");
    write(consumer.root.path(), "foreign/src/lib.rs", SERVICES);
    for (name, sibling, body) in [
        (
            "missing factory module still fails closed",
            "",
            "pub fn build() -> impl foreign::ServiceInterface { foreign::factory::selected() }",
        ),
        (
            "cfg(test) factory module cannot opt out non-test builds",
            "#[cfg(test)] pub mod factory { pub fn new(_: u8) {} }",
            "pub fn build(_: u8) -> impl foreign::ServiceInterface { foreign::factory::selected() }",
        ),
        (
            "re-exported module alias cannot opt out",
            "pub use crate::external_factory as factory;",
            "pub fn build(x: u8) { super::factory::new(x) }",
        ),
    ] {
        let source = format!(
            "#![allow(dead_code, unused_imports)]\n\
             pub mod external_factory {{ pub fn new(_: u8) {{}} }}\n\
             mod resources {{ pub mod query {{ pub mod run {{\n\
                 pub mod command {{}}\n\
                 {sibling}\n\
                 pub mod composition {{ {body} }}\n\
             }} }} }}"
        );
        let output = consumer.check(&source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            !output.status.success(),
            "{name} unexpectedly passed: {stderr}\n{stdout}"
        );
        assert!(
            stderr.contains("composition_construction")
                || stdout.contains("composition_construction"),
            "{name}: {stderr}\n{stdout}"
        );
    }
}

#[test]
fn legacy_cli_resource_operations_allow_build_and_keep_strict_compose_checks() {
    let consumer = NativeConsumer::new("resource-legacy-composition");
    write(
        consumer.root.path(),
        "foreign/src/lib.rs",
        &format!(
            "{SERVICES}\n{}",
            r#"
pub trait QueryServicePort {}
impl QueryServicePort for adapters::Native {}
pub struct Shared(pub adapters::Native);
impl Shared {
    pub fn read(&self) -> adapters::Native { adapters::Native }
}
pub trait RunUseCase {}
pub struct SqliteRun;
impl RunUseCase for SqliteRun {}
impl SqliteRun { pub fn open() -> Self { Self } }
"#
        ),
    );
    write(
        consumer.root.path(),
        "consumer/Cargo.toml",
        "[package]\nname='idiomatic-sh-asymptote'\nversion='0.1.0'\nedition='2024'\n\
         [lib]\nname='asymptote_cli'\n\
         [dependencies]\nforeign={path='../foreign'}\n",
    );
    assert_success(
        cargo(consumer.root.path())
            .args(["generate-lockfile", "--offline"])
            .output()
            .unwrap(),
    );
    for (name, role, body, pass) in [
        (
            "build and build_* select production adapters and call compose",
            "command",
            "pub struct Parts<S> { pub service: S }\n\
             pub fn compose<S>(parts: Parts<S>) -> S { parts.service }\n\
             pub fn build() -> impl foreign::ServiceInterface { compose(Parts { service: build_service() }) }\n\
             fn build_service() -> impl foreign::ServiceInterface { foreign::factory::selected() }",
            true,
        ),
        (
            "compose still rejects direct factory selection",
            "command",
            "pub fn compose() -> impl foreign::ServiceInterface { foreign::factory::selected() }",
            false,
        ),
        (
            "compose still rejects method returning fresh adapter",
            "command",
            "pub fn compose(c: foreign::Shared) { let _ = c.read(); }",
            false,
        ),
        (
            "compose still rejects opaque use case construction under entry sibling",
            "entry",
            "pub fn compose(_: impl foreign::RunUseCase) -> impl foreign::RunUseCase { foreign::SqliteRun::open() }",
            false,
        ),
    ] {
        let source = format!(
            "#![allow(dead_code)]\n\
             mod resources {{ pub mod ratchet {{ pub mod check {{\n\
                 pub mod {role} {{}}\n\
                 pub mod composition {{ {body} }}\n\
             }} }} }}"
        );
        let output = consumer.check(&source);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.success(), pass, "{name}: {stderr}\n{stdout}");
        if !pass {
            assert!(
                stderr.contains("composition_construction")
                    || stdout.contains("composition_construction"),
                "{name}: {stderr}\n{stdout}"
            );
        }
    }
}
