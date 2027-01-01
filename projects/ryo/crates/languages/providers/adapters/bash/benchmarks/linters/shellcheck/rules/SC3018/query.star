load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    e = select.ast(["postfix-expression", "unary-expression"])
    return e.has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))"))).has(e.static_name.is_(["++", "--"]))

QUERY = query(
    arm0(),
    suppress = suppress(["SC3018"]),
)
