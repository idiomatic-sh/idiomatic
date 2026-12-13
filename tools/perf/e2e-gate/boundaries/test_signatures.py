"""Verify the contract checker against actual compiled Rust signatures."""

import json
import subprocess
import tempfile
import unittest
from pathlib import Path

import tomllib

import signatures

ROOT = Path(__file__).resolve().parents[4] / "projects/ryo"
NIGHTLY = (
    "+"
    + tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["metadata"]["api"][
        "nightly"
    ]
)


class CompiledContracts(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.cwd = Path(temp.name)
        self.docs = {}

    def compile(self, source, name="example", deps=()):
        file = self.cwd / f"{name}.rs"
        file.write_text(source)
        flags = ["--edition=2024", "--crate-type=lib", str(file)]
        for dep in deps:
            flags.extend(["--extern", f"{dep}=lib{dep}.rlib"])
        subprocess.run(["rustc", NIGHTLY, *flags], cwd=self.cwd, check=True)
        subprocess.run(
            [
                "rustdoc",
                NIGHTLY,
                "-Zunstable-options",
                "--document-hidden-items",
                "--document-private-items",
                "--output-format=json",
                *flags,
            ],
            cwd=self.cwd,
            check=True,
        )
        self.docs[name] = ((name, "domain"), self.cwd / "doc" / f"{name}.json")

    def pairs(self):
        return {
            ("::".join(a), "::".join(b)) for a, b in signatures.violations(self.docs)[1]
        }

    def test_compiled_factory_has_one_direct_opaque_constructor(self):
        new = "pub fn new() -> impl Fn() -> u8 { || 1 }"
        factory = "pub mod factory;"
        for body, root, expected in (
            (new + "fn helper() {}", factory, []),
            ("pub fn new() -> Result<impl Copy, ()> { Ok(1) }", factory, []),
            ("", factory, ["missing public factory::new"]),
            (
                new
                + "macro_rules! another { () => { pub fn build() {} } } another!();",
                factory,
                ["unexpected factory export build"],
            ),
            (new, factory + "mod port { pub mod factory { pub fn build() {} } }", []),
            (
                "pub fn new() -> u8 { 1 }",
                factory,
                ["factory::new must return a contract"],
            ),
            (
                new,
                factory + "pub use factory::new as other;",
                ["forbidden factory alias example::other"],
            ),
        ):
            with self.subTest(body=body, root=root):
                (self.cwd / "factory.rs").write_text(body)
                self.compile(root)
                factories, _ = signatures.violations(self.docs)
                self.assertEqual(factories, [("example", error) for error in expected])

    def test_registration_is_only_a_provider_contract(self):
        self.compile(
            """
            pub trait LanguageRegistration<I> { type Registered; }
            pub struct FixedNamesError;
        """,
            name="ryo_language",
        )
        (self.cwd / "factory.rs").write_text("""
            use ryo_language::{LanguageRegistration, FixedNamesError};
            pub fn new<I, R: LanguageRegistration<I>>() -> Result<R::Registered, FixedNamesError> {
                loop {}
            }
        """)
        self.compile("pub mod factory;", deps=("ryo_language",))
        file = self.docs["example"][1]
        for role, valid in (("language", True), ("workflow", False)):
            errors, _ = signatures.violations({"example": (("example", role), file)})
            self.assertEqual(not errors, valid)

    def test_nested_signatures_and_private_field(self):
        self.compile("""
            #![allow(dead_code)]
            mod backend {
                pub struct Hidden;
                pub trait Bound {}
            }
            pub mod catalog {
                pub mod types {
                    use crate::backend::Hidden;
                    pub struct Wrapper(Hidden);
                    pub struct Report { pub field: Vec<Option<Box<Hidden>>> }
                    pub enum Error {
                        Payload { detail: Hidden },
                        Pair(u8, Hidden),
                    }
                    pub type Alias = Option<Hidden>;
                    impl Wrapper {
                        fn private(&self) -> &Hidden { &self.0 }
                        pub fn inspect(&self) -> &Hidden { &self.0 }
                    }
                }
                pub mod interface {
                    use crate::backend::{Hidden, Bound};
                    pub trait Lookup: Bound {
                        type Item: Bound;
                        fn by_id(&self, id: u32) -> Option<Hidden>;
                        fn fetch<T>(&self, item: T) where T: Bound;
                    }
                }
            }
        """)
        private = "example::backend::"
        expected = {
            ("types::Report::field", "Hidden"),
            ("types::Error::Payload::detail", "Hidden"),
            ("types::Error::Pair::1", "Hidden"),
            ("types::Alias", "Hidden"),
            ("types::Wrapper::inspect", "Hidden"),
            ("interface::Lookup", "Bound"),
            ("interface::Lookup::Item", "Bound"),
            ("interface::Lookup::by_id", "Hidden"),
            ("interface::Lookup::fetch", "Bound"),
        }
        self.assertEqual(
            self.pairs(), {("example::catalog::" + a, private + b) for a, b in expected}
        )

    def test_private_storage_stays_private_until_a_trait_returns_it(self):
        self.compile("""
            pub mod pricing {
                pub mod types {
                    pub(super) struct Storage;
                    pub struct Opaque(Storage);
                    pub struct Key(Storage);
                    impl AsRef<Storage> for Key {
                        fn as_ref(&self) -> &Storage { &self.0 }
                    }
                }
            }
        """)
        self.assertEqual(
            self.pairs(),
            {
                (
                    "example::pricing::types::Key" + suffix,
                    "example::pricing::types::Storage",
                )
                for suffix in ("", "::as_ref")
            },
        )

    def test_expansion_associated_types_and_private_implementation(self):
        self.compile("""
            mod hidden {
                pub struct Payload;
                pub struct Internal;
                impl Internal { pub fn inspect(&self) -> Payload { Payload } }
            }
            pub mod feature {
                pub mod types {
                    use crate::hidden::Payload;
                    pub struct Handle;
                    impl Iterator for Handle {
                        type Item = Payload;
                        fn next(&mut self) -> Option<Self::Item> { None }
                    }
                    macro_rules! publish { () => {
                        #[doc(hidden)] pub fn generated() -> Payload { Payload }
                    } }
                    publish!();
                }
            }
        """)
        self.assertEqual(
            self.pairs(),
            {
                ("example::feature::types::" + key, "example::hidden::Payload")
                for key in ("Handle::Item", "generated")
            },
        )

    def test_producer_role_controls_dependency_references(self):
        self.compile(
            """
            pub mod prices {
                pub mod types { pub struct Amount; }
                pub mod service { pub struct Internal; }
            }
        """,
            "base",
        )
        self.compile(
            """
            pub mod cart {
                pub mod types {
                    pub struct Cart {
                        pub price: base::prices::types::Amount,
                        pub other: Option<base::prices::service::Internal>,
                    }
                }
            }
        """,
            "order",
            ["base"],
        )
        self.assertEqual(
            self.pairs(),
            {("order::cart::types::Cart::other", "base::prices::service::Internal")},
        )

    def test_incomplete_document_cannot_pass(self):
        self.compile("pub mod catalog {}")
        file = self.docs["example"][1]
        data = json.loads(file.read_bytes())
        for key, value in (("includes_private", False), ("format_version", 0)):
            file.write_text(json.dumps({**data, key: value}))
            with self.assertRaises(ValueError):
                self.pairs()

    def test_sdk_facade_preserves_the_owner_of_nested_reexports(self):
        self.compile("""
            mod domain { pub struct State; }
            mod resources {
                pub mod billing {
                    mod pay {
                        pub mod types { pub struct Receipt; }
                        pub mod entry {
                            pub fn submit(_: super::types::Receipt) -> crate::domain::State {
                                crate::domain::State
                            }
                        }
                    }
                    pub use pay::{types::Receipt, entry::submit};
                    pub use crate::domain::State;
                }
            }
            pub use resources::billing;
        """)
        self.docs["example"] = (("example", "sdk"), self.docs["example"][1])
        self.assertEqual(
            self.pairs(),
            {
                (
                    "example::resources::billing::pay::entry::submit",
                    "example::domain::State",
                )
            },
        )

    def test_external_reexport_keeps_its_module(self):
        self.compile("pub mod services { pub struct Hidden; }", "base")
        self.compile(
            """
            pub mod prices {
                pub use base::services::Hidden as Cost;
            }
        """,
            "client",
            ["base"],
        )
        self.assertEqual(
            self.pairs(), {("client::prices::Cost", "base::services::Hidden")}
        )

    def test_cli_runner_is_public_data(self):
        self.compile("""
            pub mod resources {
                pub struct Runner;
                pub fn command() -> Runner { Runner }
            }
        """)
        self.docs["example"] = (("example", "cli"), self.docs["example"][1])
        self.assertEqual(self.pairs(), set())

    def test_feature_artifacts_and_hidden_generated_output(self):
        (self.cwd / "Cargo.toml").write_text(f"""
            [workspace]
            members = ["crates/*"]
            resolver = "3"
            [workspace.metadata.api]
            nightly = "{NIGHTLY[1:]}"
        """)
        (self.cwd / "tastemaker.toml").write_text("""
            [[specs]]
            spec = "idiomatic.ryo/domain-crate"
            include = ["crates/{name}"]
        """)
        for name in ("base", "shop"):
            root = self.cwd / "crates" / name
            (root / "src").mkdir(parents=True)
            (root / "Cargo.toml").write_text(f"""
                [package]
                name = "{name}"
                version = "0.1.0"
                edition = "2024"
                [features]
                extra = []
            """)
        (self.cwd / "crates/base/src/lib.rs").write_text("""
            pub mod billing {
                pub mod types { pub struct Receipt; }
                pub mod service { pub struct Ledger; }
            }
        """)
        root = self.cwd / "crates/shop"
        with (root / "Cargo.toml").open("a") as manifest:
            manifest.write('[dependencies]\nbase = { path = "../base" }\n')
        (root / "src/lib.rs").write_text("""
            pub mod purchase {
                pub mod interface {
                    pub trait Checkout {
                        fn charge(&self) -> base::billing::types::Receipt;
                        #[cfg(feature="extra")]
                        #[doc(hidden)]
                        fn ledger(&self) -> base::billing::service::Ledger;
                    }
                }
            }
        """)
        subprocess.run(
            ["cargo", NIGHTLY, "generate-lockfile", "--offline"],
            cwd=self.cwd,
            check=True,
        )
        default = signatures.documents(self.cwd, False)
        extra = signatures.documents(self.cwd, True)
        self.assertEqual(signatures.violations(default)[1], [])
        self.assertEqual(
            signatures.violations(extra)[1],
            [
                (
                    ("shop", "purchase", "interface", "Checkout", "ledger"),
                    ("base", "billing", "service", "Ledger"),
                )
            ],
        )

    def test_sealed_impl_and_public_trait_declared_later(self):
        self.compile("""
            pub mod rail { pub mod types {
                pub struct Fare;
                impl crate::hidden::Seal for Fare {
                    type Detail = crate::hidden::Detail;
                }
                impl crate::rail::interface::Quote for Fare {
                    type Receipt = crate::hidden::Receipt;
                }
            }
            pub mod interface { pub trait Quote { type Receipt; } } }
            mod hidden {
                pub trait Seal { type Detail; }
                pub struct Detail;
                pub struct Receipt;
            }
        """)
        self.assertEqual(
            self.pairs(),
            {("example::rail::types::Fare::Receipt", "example::hidden::Receipt")},
        )

    def test_glob_retains_nested_signatures_and_rejects_unresolved_exports(self):
        self.compile("""
            mod secret { pub struct Detail; }
            mod direct { pub struct Row { pub field: crate::secret::Detail } }
            pub use direct::*;
        """)
        self.assertEqual(
            self.pairs(), {("example::direct::Row::field", "example::secret::Detail")}
        )
        file = self.docs["example"][1]
        data = json.loads(file.read_bytes())
        for item in data["index"].values():
            if "use" in item["inner"]:
                item["inner"]["use"]["id"] = None
        file.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "Unresolved public use direct"):
            self.pairs()

    def test_public_trait_impls_for_foreign_generic_and_borrowed_types(self):
        self.compile("""
            mod hidden { pub struct Receipt; pub struct Private; }
            pub mod sales {
                pub mod interface {
                    pub trait Quote { type Output; }
                    pub trait Info { type Item; }
                }
                pub mod types { pub struct Handle; }
            }
            use sales::{interface::{Quote, Info}, types::Handle};
            impl Quote for String { type Output = hidden::Receipt; }
            impl Quote for hidden::Private { type Output = hidden::Private; }
            impl<T> Info for T { type Item = hidden::Receipt; }
            impl AsRef<hidden::Receipt> for &Handle {
                fn as_ref(&self) -> &hidden::Receipt { &hidden::Receipt }
            }
        """)
        self.assertEqual(
            self.pairs(),
            {
                ("example::sales::" + name, "example::hidden::Receipt")
                for name in (
                    "interface::Quote::Output",
                    "interface::Info::Item",
                    "types::Handle",
                    "types::Handle::as_ref",
                )
            },
        )
