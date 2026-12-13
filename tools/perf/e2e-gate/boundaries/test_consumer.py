# /// script
# requires-python = ">=3.11"
# dependencies = ["pytest==9.1.1"]
# ///
"""Exercise the import checker using real Rust producers and external consumers."""

import subprocess
import tempfile
import unittest
from pathlib import Path

import consumer


class ConsumerTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.lib = self.root / "libexample.rmeta"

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
