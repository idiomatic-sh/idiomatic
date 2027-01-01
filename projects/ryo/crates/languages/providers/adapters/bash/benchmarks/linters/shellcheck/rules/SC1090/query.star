load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    a = field("argument", ["simple-expansion", "expansion", "command-substitution"])
    return c.has(a.first()).no(leading("comment", matches = r"^#\s*shellcheck\s+.*source=")).has(c.static_name.is_(["source", "."])).emit(a)

def arm1():
    c = select.ast("command")
    s = field("argument", ["string", "concatenation"])
    return c.has(s.has(child(["simple-expansion", "expansion", "command-substitution"])).first()).no(leading("comment", matches = r"^#\s*shellcheck\s+.*source=")).has(c.static_name.is_(["source", "."])).emit(s)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC1090"]),
)
