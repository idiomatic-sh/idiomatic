"""What every `asymptote.toml` promises under Asymptote 0.2.2: literal tools, `groups` arrays, no retired `inputs` or `group` keys."""

from __future__ import annotations

import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def test_every_manifest_uses_asymptote_0_2_2_schema() -> None:
    root_manifest = tomllib.loads((ROOT / "asymptote.toml").read_text(encoding="utf-8"))
    assert root_manifest["asymptote"] == "0.2.2"
    for manifest in [ROOT / "asymptote.toml", *sorted(ROOT.glob("projects/*/asymptote.toml"))]:
        data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        for tool in data.get("tools", []):
            assert "inputs" not in tool, f"{manifest}: {tool['id']} still declares retired `inputs`"
            assert "group" not in tool, f"{manifest}: {tool['id']} still declares retired singular `group`"
            assert isinstance(tool.get("groups"), list) and tool["groups"], f"{manifest}: {tool['id']} must declare nonempty `groups`"
            assert all(isinstance(g, str) and g for g in tool["groups"]), f"{manifest}: {tool['id']} has empty group label"
            if "target" in tool:
                assert isinstance(tool["target"], str) and tool["target"].strip(), f"{manifest}: {tool['id']} has invalid target"
                assert not tool["target"].startswith(("/", ":")), f"{manifest}: {tool['id']} target must be manifest-relative"
