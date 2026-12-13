"""Git-backed checks for the operator capture deletion guard."""

import subprocess
import tempfile
import unittest
from pathlib import Path

if __package__:
    from .operator_baseline import FIXTURES, check
else:
    from operator_baseline import FIXTURES, check


class OperatorBaselineTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.file = self.root / FIXTURES / "run/workload/case.toml"
        self.file.parent.mkdir(parents=True)
        self.file.write_text(
            '[operations]\nfirst = 1\nsecond = 1\n"qualified.other" = 1\n'
        )
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        subprocess.run(["git", "add", "."], cwd=self.root, check=True)
        subprocess.run(
            [
                "git",
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-qm",
                "baseline",
            ],
            cwd=self.root,
            check=True,
        )

    def test_relocation_and_new_operators(self):
        other = self.file.parent.parent / "moved/case.toml"
        other.parent.mkdir()
        self.file.unlink()
        other.write_text("[operations]\nfirst = 2\nsecond = 1\nthird = 1\n")
        check(self.root, "HEAD")

    def test_complete_erasure(self):
        self.file.unlink()
        with self.assertRaisesRegex(ValueError, "first, second"):
            check(self.root, "HEAD")

    def test_renaming_cannot_replace_an_identity(self):
        self.file.write_text("[operations]\nthird = 1\nsecond = 1\n")
        with self.assertRaisesRegex(ValueError, "first"):
            check(self.root, "HEAD")

    def test_deeper_decoy_or_boolean_does_not_count(self):
        decoy = self.file.parent / "deeper/case.toml"
        decoy.parent.mkdir()
        self.file.rename(decoy)
        self.file.write_text("[operations]\nfirst = true\nsecond = 1\n")
        with self.assertRaisesRegex(ValueError, "first"):
            check(self.root, "HEAD")

    def test_no_base_fails_closed(self):
        with self.assertRaisesRegex(ValueError, "Missing Git comparison base"):
            check(self.root, "")
        with self.assertRaises(subprocess.CalledProcessError):
            check(self.root, "unavailable")


if __name__ == "__main__":
    unittest.main()
