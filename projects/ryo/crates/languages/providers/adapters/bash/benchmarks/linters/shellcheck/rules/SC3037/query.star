load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    w = field("argument", "word")
    return c.has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))")), w.has(child("word-lex", matches = r"^-[neE]+$")).first()).has(c.static_name.is_("echo")).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["SC3037"]),
)
