load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    d = select.ast("declaration-command")
    return d.has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))"))).has(d.static_name.is_("local"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC3043"]),
)
