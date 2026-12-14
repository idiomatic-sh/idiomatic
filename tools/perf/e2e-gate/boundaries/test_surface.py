"""Run uv run --with tree-sitter==0.27.0 --with tree-sitter-rust==0.24.2 test_surface.py."""

import tempfile
import unittest
from pathlib import Path

import surface


class SurfaceTests(unittest.TestCase):
    def test_visibility(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "lib.rs").write_text("""
                pub mod x;
                mod hidden {
                    pub mod api {pub struct A; pub enum B {} pub(crate) type Local = ();}
                    pub struct Concealed;
                    #[macro_export] macro_rules! demo {() => {}}
                }
                pub use hidden::api::{self as facade, A};
                pub use x::types::*;
                #[cfg(test)] pub mod missing;
                #[cfg(all(test, unix))] pub mod helper;
                #[cfg(all(any(unix, windows), test))] pub mod support;
                #[cfg(any(test, feature = "extra"))] pub fn feature_entry() {}
                pub(crate) fn helper(){}
            """)
            (root / "x.rs").write_text(
                "pub mod types; pub mod service {pub fn make(){}}"
            )
            (root / "x").mkdir()
            (root / "x/types.rs").write_text("""
                pub struct C;
                pub use crate::hidden::api::B as Alias;
                impl C {pub fn new()->Self {C}}
            """)
            before, dropped = surface.scan("domain", root)
            self.assertEqual(
                dict(before), {"type": 3, "mod": 4, "fn": 2, "use": 5, "macro": 1}
            )
            self.assertEqual(dict(dropped), {"type": 2, "mod": 2, "fn": 2, "use": 5})

    def test_forwarded_private_implementation_loses_its_binding(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "lib.rs").write_text("mod resources; pub use resources::query;")
            (root / "resources.rs").write_text("pub mod query;")
            (root / "resources").mkdir()
            (root / "resources/query.rs").write_text(
                "mod composition { pub struct Concrete; } pub use composition::Concrete;"
            )
            before, dropped = surface.scan("sdk", root)
            self.assertEqual(before["use"], 2)
            self.assertEqual(dropped["use"], 1)
            self.assertEqual(dropped["type"], 1)

    def test_sdk_cannot_forward_a_factory_module_or_its_functions(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "lib.rs").write_text("""
                pub mod factory;
                pub use factory as alternate;
                pub use factory::*;
                pub use ryo_other::factory::new as build_other;
            """)
            (root / "factory.rs").write_text("pub fn new() -> impl Copy { 0 }")
            before, dropped = surface.scan("sdk", root)
            self.assertEqual(before["use"], 3)
            self.assertEqual(dict(dropped), {"use": 3})

    def test_roles_and_restricted_declarations(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "crates/providers/example").mkdir(parents=True)
            (root / "crates/providers/group/inner").mkdir(parents=True)
            (root / "tastemaker.toml").write_text("""
                [[specs]]
                spec = "idiomatic.ryo/language-crate"
                include = ["crates/providers/{lang}", "crates/providers/group/inner"]
                exclude = ["crates/providers/group"]
            """)
            self.assertEqual(
                surface.placements(root / "crates"), {"providers/example": "language"}
            )
            manifest = root / "tastemaker.toml"
            manifest.write_text(
                manifest.read_text().replace(
                    '"crates/providers/group"', '{ placed-by = "x" }'
                )
            )
            with self.assertRaisesRegex(TypeError, "path exclusion"):
                surface.placements(root / "crates")
        self.assertFalse(surface.admits("domain", ("x", "types"), "mod", True))
        self.assertFalse(surface.admits("cli", ("resources", "Alias"), "type", True))

    def test_locked_group_discovers_siblings_and_excludes_only_its_container(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            crates = root / "crates"
            for subdir in ("one", "two", "storage/api", "storage/backends/disk"):
                (crates / "parts" / subdir).mkdir(parents=True)
            (root / "tastemaker.toml").write_text("""
                [[specs]]
                spec = "idiomatic.ryo/group"
                include = ["crates/parts"]
            """)
            (root / "tastemaker.lock").write_text("""
                [packages."idiomatic.ryo".specs]
                group = "0.1.0"
            """)
            group = root / "tastemaker/specs/group/0.1.0"
            group.mkdir(parents=True)
            (group / "spec.toml").write_text("""
                [[specs]]
                spec = "idiomatic.ryo/domain-crate@0.2.0"
                include = ["{component}"]
                exclude = ["storage"]
                [[specs]]
                spec = "idiomatic.ryo/domain-crate@0.2.0"
                include = ["storage/api"]
                [[specs]]
                spec = "idiomatic.ryo/domain-adapter-crate@0.2.0"
                include = ["storage/backends/{implementation}"]
            """)
            self.assertEqual(
                surface.placements(crates),
                {
                    "parts/one": "domain",
                    "parts/two": "domain",
                    "parts/storage/api": "domain",
                    "parts/storage/backends/disk": "domain-adapter",
                },
            )

    def test_all_roles_share_the_factory_boundary(self):
        for role in ("domain", "domain-adapter", "workflow", "sdk", "language", "cli"):
            with self.subTest(role=role):
                self.assertTrue(surface.admits(role, ("factory",), "mod"))
                self.assertTrue(surface.admits(role, ("factory", "new"), "fn"))
                self.assertFalse(surface.admits(role, ("factory", "linked"), "fn"))
                self.assertFalse(surface.admits(role, ("factory", "Worker"), "type"))
                self.assertFalse(surface.admits(role, ("composition",), "mod"))

    def test_policy(self):
        cases = [
            ("sdk", "resources::query::Thing", "use", True),
            ("sdk", "client::Internal", "type", False),
            ("sdk", "resources::sales::pay::connections::Store", "type", False),
            ("sdk", "resources::sales::pay::types::Receipt", "type", True),
            ("sdk", "resources::query::composition", "mod", False),
            ("language", "settings::composition", "mod", False),
            ("sdk", "resources::query::service", "mod", False),
            ("sdk", "resources::query::Hidden", "type", False),
            ("sdk", "resources::query::validate", "mod", True),
            ("cli", "resources::query", "mod", False),
            ("cli", "resources::run", "fn", True),
            ("cli", "output", "mod", False),
            ("domain-adapter", "composition::create", "fn", False),
            ("domain-adapter", "composition::Store", "type", False),
            ("domain-adapter", "scan::Execute", "trait", False),
            ("workflow", "inbound::Hidden", "type", False),
            ("language", "parse", "fn", False),
            ("language", "register", "fn", False),
            ("language", "factory::register_with_settings", "fn", False),
            ("language", "factory::linked_with_settings", "fn", False),
            ("language", "factory::other", "fn", False),
            ("language", "GoPoint", "use", False),
            ("language", "settings::types::Setting", "type", True),
            (
                "workflow",
                "inbound::use_cases::rows::interface::Read",
                "trait",
                True,
            ),
            (
                "workflow",
                "inbound::use_cases::rows::service::Read",
                "type",
                False,
            ),
            ("workflow", "outbound::read::interface::Read", "trait", False),
            ("domain-adapter", "scan::concepts::read::interface::Read", "trait", False),
            ("domain-adapter", "scan::types::Read", "type", True),
        ]
        for crate, key, kind, expected in cases:
            with self.subTest(crate=crate, key=key):
                self.assertEqual(
                    surface.admits(crate, tuple(key.split("::")), kind), expected
                )


if __name__ == "__main__":
    unittest.main()
