load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = select.ast("comment", starts_with = "#", matches = r"[()\[\]{}:=%]|return|break|continue|import", line_head = True)
    return c.has(c.text.matches(r"^[#\s]+(?:import\s+[a-zA-Z_][a-zA-Z0-9_.]*(?:\s|,|#|$)|from\s+[.a-zA-Z0-9_]+\s+import\s+|(?:return|yield|raise|assert|del|global|nonlocal)\s+\S|(?:elif\s+.*|except(?:\s+(?:[\w.]+(?:\s+as\s+\w+)?|\([\w.,\s]+\)))?\s*|case\s+\w+\s*|else\s*|try\s*|finally\s*):|(?:pass|break|continue)\s*(?:#.*)?$|[a-zA-Z_][a-zA-Z0-9_.]*\s*\([^#]*\)\s*(?:#.*)?$|[\x22']\w+[\x22']\s*:.+[,{]\s*(?:#.*)?$|[()\[\]{}][()\[\]{}\s]*\s*(?:#.*)?$|(?:[(\[]\s*)?(?:\w+\s*,\s*)*\w+\s*(?:[)\]]\s*)?=.*[(\[{]\s*(?:#.*)?$|[a-zA-Z_][a-zA-Z0-9_.]*(?:\s*\[[^\]]+\])?\s*(?::[^=]+)?(?:\+|-|\*|/|//|%|\*\*|&|\||\^|<<|>>)?=\s*[^=])"), c.text.matches(not_(r"^[#\s]*(?:(?:TODO|FIXME|XXX)(?:$|[ :(])|pyright|pyrefly|ruff\s*:\s*(?:disable|enable|ignore|file-ignore)|mypy:|(?:type|ty):\s*ignore|SPDX-License-Identifier:|fmt:\s*(?:on|off|skip)|(?:end)?region|(?i:noqa|pylint|nosec|isort:\s*(?:on|off|skip|split|dont-add-imports)|(?:en)?coding[:=][ \t]*[-_.a-z0-9]+)|language=[-_.a-zA-Z0-9]+)")), c.text.matches(not_(r"^[#\s]*[^#\s].*#\d")), c.text.matches(not_(r"^[#\s]+[a-zA-Z_][a-zA-Z0-9_.]*\s*:\s*[^=]+=\s*[a-zA-Z_][a-zA-Z0-9_.]*\(\s*$")))

def arm1():
    h = child("comment", line_head = True, text = "# /// script")
    c = child("comment", line_head = True)
    e = child("comment", line_head = True, text = "# ///")
    return select.ast("module").has(h.first(), c, e.last()).has(h.column.is_(1), h.end.is_(le(c.start)), c.end.is_(le(e.start)), between(h, e).matches(not_(r"\r?\n(?:#[^ \r\n]|[^#\r\n])"))).emit(c)

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["ERA001"]),
)
