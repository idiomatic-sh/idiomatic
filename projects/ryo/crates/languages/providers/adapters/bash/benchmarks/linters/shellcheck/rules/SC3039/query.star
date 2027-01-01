load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))"))).has(c.static_name.is_("let"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC3039"]),
)
