load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    b = select.ast("binary-expression")
    return b.has(ancestor("test-command", static_name = "["), ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))"))).has(b.static_name.is_("=="))

QUERY = query(
    arm0(),
    suppress = suppress(["SC3014"]),
)
