# /// script
# requires-python = ">=3.11"
# dependencies = ["pytest==9.1.1"]
# ///
"""Exercise the import checker using real Rust producers and external consumers."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import consumer

FACTORY = "pub fn new() -> impl Iterator<Item=u8> { 0..1 }"


class ConsumerTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.lib = self.root / "libexample.rmeta"
        (self.root / "factory.rs").write_text(FACTORY)

    def compile(self, code):
        source = self.root / "lib.rs"
        source.write_text(code)
        subprocess.run(
            [
                "rustc",
                "--edition=2024",
                "--crate-type=lib",
                "--crate-name=example",
                "--emit=metadata",
                source,
                "-o",
                self.lib,
            ],
            check=True,
            cwd=self.root,
            capture_output=True,
        )

    def publication_gaps(self, role, code, files=None):
        for path, content in (files or {}).items():
            target = self.root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(content)
        self.compile(code)
        inventory = consumer.Publications()
        routes = consumer.routes(role, self.root, publications=inventory)
        actual = consumer.accessible(self.root, self.lib, [], routes)
        return list(inventory.missing(role, self.root, actual))

    def test_higher_ranked_bound_after_an_opaque_factory_contract(self):
        code = """
            pub mod factory;
            pub trait Policy { type Pending<'a>; }
            impl Policy for () { type Pending<'a> = (); }
        """
        factory = """
            pub fn new() -> impl Copy
                + for<'a> Into<<() as crate::Policy>::Pending<'a>> {}
            pub struct Leak;
        """
        source = self.root / "factory.rs"
        source.write_text(factory)
        self.compile(code)
        inventory = consumer.Publications()
        routes = consumer.routes("domain-adapter", self.root, publications=inventory)
        self.assertTrue(routes["factory::new"])
        self.assertFalse(routes["factory::Leak"])
        result = inventory.factory_return
        self.assertTrue(consumer.factory_result("domain-adapter", result))
        first, second = result.named_children
        self.assertEqual(first.child_by_field_name("trait").text, b"Copy")
        self.assertEqual(second.child_by_field_name("type").text, b"Into")
        self.assertEqual(second.start_byte, factory.index("Into"))

        for malformed in (
            factory.replace("for<'a>", "for<'a +>"),
            factory + "pub struct Broken { field: }",
        ):
            with self.subTest(malformed=malformed):
                source.write_text(malformed)
                with self.assertRaises(ValueError):
                    consumer.routes("domain-adapter", self.root)

    def test_opaque_bounds_in_functions_and_trait_signatures(self):
        for bounds in (
            "Copy + for<'a> Fn(&'a str)",
            "Copy + for<'a> Send",
            "Copy + for<'a> std::marker::Send",
            "Copy + for<'a> crate::A<'a>",
            "Copy + for<'a> std::ops::Fn(&'a str)",
            "Copy + for<'a> A<'a> + for<'b> B<'b>",
            "Copy + for<'a> A<'a> + Send",
            "Copy + Send + for<'a> A<'a>",
        ):
            with self.subTest(bounds=bounds):
                code = f"""
                    pub trait A<'a> {{}}
                    pub trait B<'a> {{}}
                    pub trait Read {{ fn read() -> impl {bounds}; }}
                    pub fn read() -> impl {bounds} {{ |_: &str| {{}} }}
                    impl<'a, T> A<'a> for T {{}}
                    impl<'a, T> B<'a> for T {{}}
                """
                self.compile(code)
                routes = consumer.routes("domain-adapter", self.root)
                self.assertIn("Read", routes)
                self.assertIn("read", routes)

    def test_contracts_in_directory_modules(self):
        self.assertEqual(
            self.publication_gaps(
                "domain",
                "pub mod factory; pub mod stock;",
                {
                    "stock/mod.rs": "mod service; pub mod types;",
                    "stock/service/mod.rs": "",
                    "stock/types.rs": "pub struct Item;",
                },
            ),
            ["callable immediate concept interface for stock"],
        )

    def test_empty_library_cannot_satisfy_a_role(self):
        self.compile("pub(crate) fn internal() {}")
        for role in ("domain", "domain-adapter", "workflow", "sdk", "language", "cli"):
            with self.subTest(role=role):
                self.assertIn(
                    "public factory::new in src/factory.rs",
                    list(consumer.Publications().missing(role, self.root, set())),
                )

    def test_data_only_and_behavioral_domains(self):
        root = "pub mod factory; pub mod color;"
        files = {
            "color.rs": "pub mod types;",
            "color/types.rs": "pub struct Sample<'a>(pub &'a str);",
        }
        self.assertFalse(self.publication_gaps("domain", root, files))
        files.update(
            {
                "color.rs": "pub mod types; pub mod interface;",
                "color/interface.rs": "pub trait Mix { fn mix(&self); }",
            }
        )
        self.assertFalse(self.publication_gaps("domain", root, files))
        files["color/interface.rs"] = "pub trait Mix { #[cfg(test)] fn mix(&self); }"
        self.assertTrue(self.publication_gaps("domain", root, files))
        self.assertTrue(self.publication_gaps("domain", "pub mod factory; mod color;"))

    def source_gaps(self, role, files):
        for path, content in files.items():
            target = self.root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(content)
        inventory = consumer.Publications()
        routes = consumer.routes(role, self.root, publications=inventory)
        return list(inventory.missing(role, self.root, routes))

    def test_domain_checks_each_public_contract_only(self):
        files = {
            "lib.rs": "pub mod factory; pub mod paint; pub mod draw; mod helper;",
            "paint.rs": "pub mod interface;",
            "paint/interface.rs": "pub trait Paint { fn paint(&self); }",
            "helper.rs": "mod service;",
            "helper/service.rs": "fn private() {}",
            "draw.rs": "mod service;",
            "draw/service.rs": "pub struct Brush;",
        }
        gap = ["callable immediate concept interface for draw"]
        self.assertEqual(self.source_gaps("domain", files), gap)
        files["draw.rs"] += "pub mod interface;"
        files["draw/interface.rs"] = "pub trait Draw { fn new() -> Self; }"
        self.assertEqual(self.source_gaps("domain", files), gap)
        files["draw/interface.rs"] = "pub trait Draw { fn sketch(&self); }"
        self.assertFalse(self.source_gaps("domain", files))

    def test_sdk_inherent_methods_cannot_replace_the_entry_contract(self):
        files = {
            "lib.rs": "pub mod factory; pub mod resources;",
            "resources.rs": "pub mod maps;",
            "resources/maps.rs": "mod draw; pub use draw::types::Pen;",
            "resources/maps/draw.rs": "pub(crate) mod types; mod entry;",
            "resources/maps/draw/types.rs": "pub struct Pen;",
            "resources/maps/draw/entry.rs": "use super::types::Pen;",
        }
        self.assertTrue(self.source_gaps("sdk", files))
        for module in ("types", "entry"):
            path = f"resources/maps/draw/{module}.rs"
            change = {path: files[path] + "impl Pen { pub fn ink(&self) {} }"}
            self.assertTrue(self.source_gaps("sdk", files | change))

    def test_factory_requires_a_public_file_and_contract_results(self):
        role = "domain-adapter"
        root = "pub mod factory;"
        for code in ("", "mod factory;", "pub mod factory {" + FACTORY + "}"):
            self.assertTrue(self.publication_gaps(role, code))
        for invalid in (
            "pub fn new() {}",
            "pub fn new() -> usize { 1 }",
            "pub fn new() -> Result<u8, impl Copy> { Err(0) }",
        ):
            files = {"factory.rs": invalid}
            self.assertTrue(self.publication_gaps(role, root, files))
        files = {"factory.rs": "pub fn new() -> Result<impl Copy + Send, ()> { Ok(1) }"}
        self.assertFalse(self.publication_gaps(role, root, files))
        (self.root / "factory.rs").unlink()
        self.assertTrue(self.publication_gaps(role, root, {"factory/mod.rs": FACTORY}))

    def test_workflow_keeps_the_owned_contract_and_publication(self):
        root = "pub mod factory; pub mod inbound;"
        op = "inbound/use_cases/render/"
        files = {
            "inbound.rs": "pub mod use_cases;",
            "inbound/use_cases.rs": "pub mod render;",
            "inbound/use_cases/render.rs": "pub mod interface; pub mod types; pub mod errors;",
            op
            + "interface.rs": "pub trait Render { fn render(&self, s: &str) -> usize; }",
            op + "types.rs": "pub struct Input<'a>(pub &'a str);",
            op + "errors.rs": "pub enum Problem { Invalid }",
        }
        self.assertFalse(self.publication_gaps("workflow", root, files))
        for part in ("errors", "types", "interface"):
            with self.subTest(part=part):
                edited = files | {op + part + ".rs": ""}
                self.assertEqual(
                    len(self.publication_gaps("workflow", root, edited)), 1
                )

    def test_factory_has_one_public_new_even_for_providers(self):
        root = "pub mod factory;"
        other = "pub fn linked() -> impl Copy { 0 }"
        for role in ("language", "domain-adapter"):
            with self.subTest(role=role):
                self.assertTrue(
                    self.publication_gaps(role, root, {"factory.rs": other})
                )
                files = {"factory.rs": FACTORY + other + "fn private() {}"}
                self.assertFalse(self.publication_gaps(role, root, files))
                routes = consumer.routes(role, self.root)
                self.assertEqual(
                    routes,
                    {"factory": True, "factory::new": True, "factory::linked": False},
                )
                self.assertEqual(
                    consumer.accessible(self.root, self.lib, [], routes), set(routes)
                )

    def test_provider_registration_uses_the_shared_constructor_name(self):
        files = {
            "lib.rs": "pub mod factory;",
            "factory.rs": "pub fn new<R: Reg>() -> Result<R::Registered, ryo_language::FixedNamesError> { loop {} }",
        }
        self.assertFalse(self.source_gaps("language", files))
        self.assertTrue(self.source_gaps("domain-adapter", files))
        files["factory.rs"] = (
            "pub fn new<I>() -> Result<LanguageConnection<I>, FixedNamesError> { loop {} }"
        )
        self.assertTrue(self.source_gaps("language", files))

    def test_factory_alias_cannot_satisfy_the_direct_import_requirement(self):
        inventory = consumer.Publications()
        inventory.origins = {
            "factory": (("factory",), "mod"),
            "construct": (("factory", "new"), "fn"),
        }
        gaps = list(inventory.missing("sdk", self.root, set(inventory.origins)))
        self.assertIn("public factory::new in src/factory.rs", gaps)

    def test_sdk_requires_direct_factory_and_rejects_extra_aliases(self):
        for visibility in ("", "pub "):
            with self.subTest(visibility=visibility):
                self.compile(
                    visibility + "mod factory; pub use factory::new as construct;"
                )
                inventory = consumer.Publications()
                routes = consumer.routes("sdk", self.root, publications=inventory)
                actual = consumer.accessible(self.root, self.lib, [], routes)
                self.assertIn("construct", actual)
                self.assertFalse(routes["construct"])
                gaps = list(inventory.missing("sdk", self.root, actual))
                self.assertEqual(
                    "public factory::new in src/factory.rs" in gaps,
                    not visibility,
                )

    def test_sdk_rejects_free_entry_functions_and_concrete_handles(self):
        root = "pub mod factory; mod resources; pub use resources::maps as atlas;"
        files = {
            "resources.rs": "pub mod maps;",
            "resources/maps.rs": "mod draw; pub use draw::entry::paint;",
            "resources/maps/draw.rs": "pub(crate) mod entry;",
            "resources/maps/draw/entry.rs": "pub fn paint() {}",
        }
        self.assertTrue(self.publication_gaps("sdk", root, files))
        files["resources/maps.rs"] = "mod draw; pub use draw::entry::Pen;"
        files["resources/maps/draw/entry.rs"] = (
            "pub struct Pen; impl Pen { pub fn draw(&self) {} }"
        )
        self.assertTrue(self.publication_gaps("sdk", root, files))
        files["resources/maps/draw/entry.rs"] = (
            "pub struct Pen; impl Pen { fn draw(&self) {} }"
        )
        self.assertTrue(self.publication_gaps("sdk", root, files))
        files["resources/maps.rs"] = "mod draw;"
        self.assertTrue(self.publication_gaps("sdk", root, files))

    def test_sdk_requires_a_callable_contract_on_the_public_resource(self):
        root = "pub mod factory; mod resources; pub use resources::maps;"
        export = (
            "mod draw_line; pub use draw_line::interface::DrawLineEntryServicePort;"
        )
        interface = "resources/maps/draw_line/interface.rs"
        files = {
            "resources.rs": "pub mod maps;",
            "resources/maps.rs": export,
            "resources/maps/draw_line.rs": "mod entry; pub(crate) mod interface;",
            "resources/maps/draw_line/entry.rs": "struct DrawLineEntry;",
            interface: "pub trait DrawLineEntryServicePort { fn draw_line(&self); }",
        }
        self.assertFalse(self.publication_gaps("sdk", root, files))
        self.assertTrue(
            self.publication_gaps("sdk", "pub mod factory; mod resources;", files)
        )
        for method in ("fn draw_line();", "fn erase(&self);"):
            with self.subTest(method=method):
                wrong = files | {
                    interface: "pub trait DrawLineEntryServicePort {" + method + "}"
                }
                self.assertTrue(self.publication_gaps("sdk", root, wrong))

        # Re-exporting the right name from another resource must not satisfy maps.
        files["resources.rs"] += "pub mod charts;"
        files["resources/charts.rs"] = export
        for suffix in (".rs", "/entry.rs", "/interface.rs"):
            files["resources/charts/draw_line" + suffix] = files[
                "resources/maps/draw_line" + suffix
            ]
        files["resources/maps.rs"] = (
            "mod draw_line; pub use super::charts::DrawLineEntryServicePort;"
        )
        root += "pub use resources::charts;"
        self.assertEqual(
            self.publication_gaps("sdk", root, files),
            ["callable resource entry for maps::draw_line"],
        )

    def test_cli_needs_a_command_tree_and_runner(self):
        root = "pub mod factory; pub mod resources;"
        tree = "pub fn command() {}"
        args = "pub struct CommandLine(pub Vec<std::ffi::OsString>);"
        runner = (
            "pub fn new() -> impl FnOnce(crate::resources::CommandLine) -> std::process::ExitCode "
            "{ |_| std::process::ExitCode::SUCCESS }"
        )
        files = {"factory.rs": runner, "resources.rs": tree + args}
        self.assertFalse(self.publication_gaps("cli", root, files))
        self.assertTrue(
            self.publication_gaps("cli", root, files | {"resources.rs": args})
        )
        for wrong in (
            runner.replace("crate::resources::CommandLine", "()"),
            runner.replace("ExitCode", "ExitStatus").replace(
                "std::process::ExitStatus::SUCCESS", "unreachable!()"
            ),
            FACTORY,
        ):
            self.assertTrue(
                self.publication_gaps("cli", root, files | {"factory.rs": wrong})
            )
        for legacy in (
            "pub struct Shell; impl Shell { pub fn new() -> Self { Self } pub fn run(&self) {} }",
            "pub fn run() {}",
        ):
            self.assertTrue(
                self.publication_gaps("cli", root, {"resources.rs": tree + legacy})
            )

    def test_external_consumer_distinguishes_private_and_forwarded_names(self):
        rows = self.root / "rows"
        rows.mkdir()
        (self.root / "rows.rs").write_text(
            "pub mod interface; pub mod errors; pub(crate) mod service;"
        )
        (rows / "interface.rs").write_text("pub trait Read {}")
        (rows / "errors.rs").write_text("pub enum Failure { Empty }")
        (rows / "service.rs").write_text("pub struct Reader;")
        self.compile("pub mod rows; pub use rows::service::Reader as Leak;")
        self.assertEqual(
            consumer.accessible(
                self.root,
                self.lib,
                [],
                [
                    "rows::interface::Read",
                    "rows::errors::Failure",
                    "rows::service::Reader",
                    "Leak",
                ],
            ),
            {"rows::interface::Read", "rows::errors::Failure", "Leak"},
        )
        for role in ("domain", "domain-adapter"):
            paths = consumer.routes(role, self.root)
            self.assertEqual(
                {p for p, allowed in paths.items() if not allowed}, {"Leak"}
            )
            self.assertTrue(paths["rows::errors::Failure"])

    def test_external_consumer_follows_renamed_modules(self):
        self.compile("""
            mod buried {
                pub mod inner { pub struct Detail; }
            }
            pub use buried::inner as facade;
        """)
        paths = consumer.routes("domain-adapter", self.root)
        self.assertEqual(paths, {"facade": False, "facade::Detail": False})
        self.assertEqual(
            consumer.accessible(self.root, self.lib, [], paths), set(paths)
        )

    def test_cargo_feature_routes_are_probed_and_scored_in_their_own_build(self):
        package = self.root / "crates/example"
        src = package / "src"
        src.mkdir(parents=True)
        (self.root / "Cargo.toml").write_text(
            '[workspace]\nmembers = ["crates/example"]\nresolver = "3"\n'
        )
        (self.root / "tastemaker.toml").write_text(
            '[[specs]]\nspec = "idiomatic.ryo/domain-adapter-crate"\n'
            'include = ["crates/example"]\n'
        )
        (package / "Cargo.toml").write_text(
            '[package]\nname = "example"\nversion = "0.1.0"\nedition = "2024"\n'
            "[features]\ninspect = []\n"
        )
        (src / "lib.rs").write_text(
            'pub mod factory;\n#[cfg(any(test, feature = "inspect"))]\npub mod tools;'
        )
        (src / "factory.rs").write_text('#[cfg(feature = "inspect")]\n' + FACTORY)
        (src / "tools.rs").write_text("pub mod records { pub struct Leak; }")
        subprocess.run(
            ["cargo", "generate-lockfile", "--offline"], cwd=self.root, check=True
        )

        def probe(*options):
            return subprocess.run(
                [sys.executable, consumer.__file__, self.root, *options],
                text=True,
                capture_output=True,
                check=False,
                env=dict(os.environ, CARGO_TARGET_DIR=str(self.root / "target")),
            )

        default = probe()
        self.assertEqual(default.returncode, 1, default.stderr)
        self.assertEqual(
            default.stdout.splitlines(),
            ["example\tmissing public factory::new in src/factory.rs"],
            default.stderr,
        )
        enabled = probe("--all-features")
        self.assertEqual(enabled.returncode, 1, enabled.stderr)
        self.assertIn("example\ttools::records::Leak", enabled.stdout.splitlines())
        self.assertNotIn("missing public factory", enabled.stdout)

    def test_configured_out_ancestor_does_not_excuse_a_bad_descendant(self):
        code = """
            pub struct Available;
            #[cfg(all(feature = "inspect", target_os = "definitely_absent"))]
            pub mod unavailable {}
            #[cfg(any(
                test,
                feature = "inspect"
            ))]
            pub mod tools {
                pub mod records {
                    pub struct Entry;
                    pub(crate) struct Hidden;
                }
            }
        """
        self.compile(code)
        enabled = self.root / "libenabled.rmeta"
        subprocess.run(
            [
                "rustc",
                "--edition=2024",
                "--crate-type=lib",
                "--emit=metadata",
                "--crate-name=example",
                "--cfg",
                'feature="inspect"',
                "lib.rs",
                "-o",
                enabled,
            ],
            cwd=self.root,
            capture_output=True,
            check=True,
        )

        def probe(*paths):
            return consumer.accessible(
                self.root, self.lib, [], paths, enable=lambda: (enabled, [])
            )

        self.assertEqual(
            probe("Available", "tools", "tools::records::Entry"), {"Available"}
        )
        with self.assertRaisesRegex(RuntimeError, "unresolved import"):
            probe("tools::records::MissingEntry")
        with self.assertRaisesRegex(RuntimeError, "not public with features enabled"):
            probe("tools::records::Hidden")
        with self.assertRaisesRegex(RuntimeError, "unresolved import"):
            probe("unavailable")
        with self.assertRaisesRegex(RuntimeError, "unresolved import"):
            consumer.accessible(self.root, self.lib, [], ["tools"])

    def test_only_feature_diagnostics_can_trigger_an_enabled_build(self):
        self.compile("""
            #[cfg(target_os = "definitely_absent")]
            pub mod platform {}
            pub mod tools {}
        """)
        for path in (
            "misspelled",
            "platform",
            "tools::missing",
            "missing::nested::Item",
        ):
            with self.subTest(path=path), self.assertRaises(RuntimeError):
                consumer.accessible(
                    self.root,
                    self.lib,
                    [],
                    [path],
                    enable=lambda: self.fail(
                        "unrelated import error triggered a retry"
                    ),
                )

    def test_private_control_and_unrelated_failure(self):
        self.compile("pub(crate) mod implementation { pub struct Worker; }")
        self.assertFalse(
            consumer.accessible(self.root, self.lib, [], ["implementation::Worker"])
        )
        with self.assertRaisesRegex(RuntimeError, "unresolved import"):
            consumer.accessible(self.root, self.lib, [], ["missing"])
        self.lib.unlink()
        with self.assertRaises(RuntimeError):
            consumer.accessible(self.root, self.lib, [], ["implementation::Worker"])

    def test_neither_unplaced_nor_unbuilt_libraries_can_disappear(self):
        package = self.root / "crates" / "library"
        package.mkdir(parents=True)
        row = {
            "manifest_path": str(package / "Cargo.toml"),
            "id": "id",
            "name": "demo",
            "targets": [{"kind": ["lib"], "src_path": str(package / "src/lib.rs")}],
        }
        manifest = self.root / "tastemaker.toml"
        manifest.write_text("specs = []")
        with self.assertRaisesRegex(ValueError, "no architecture role"):
            consumer.libraries(self.root, [row])
        manifest.write_text(
            '[[specs]]\nspec = "idiomatic.ryo/domain-crate"\ninclude = ["crates/library"]\n'
        )
        with self.assertRaisesRegex(ValueError, "disagree"):
            consumer.libraries(self.root, [])
        self.assertEqual(
            consumer.libraries(self.root, [row]), {"id": ("library", "domain")}
        )


if __name__ == "__main__":
    unittest.main()
