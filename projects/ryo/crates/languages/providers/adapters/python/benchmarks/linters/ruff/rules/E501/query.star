load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    [
        select.line(matches = not_([r"^[ \t]*#[^\s]*$", r"^[ \t]*#[ \t]+SPDX-License-Identifier:", r"^.{0,88}[a-zA-Z][a-zA-Z0-9+.-]*://\S+[ \t]*$", r"^[^#]*#[ \t]*(?:(?:type|pyright|pyre|mypy|ty):[ \t]*ignore|(?i:noqa))\b"]), capture = r"^.{88}(.+)$"),
        select.line(matches = not_([r"^[ \t]*#[^\s]*$", r"^[ \t]*#[ \t]+SPDX-License-Identifier:", r"^.{0,88}[a-zA-Z][a-zA-Z0-9+.-]*://\S+[ \t]*$"]), capture = r"^[^#]{88}([^#]*?[^# \t])[ \t]*#[ \t]*(?:(?:type|pyright|pyre|mypy|ty):[ \t]*ignore|(?i:noqa))\b"),
    ],
    suppress = suppress(["E501"]),
)
