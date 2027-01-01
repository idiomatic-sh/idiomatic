load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    s = field("argument", "string")
    return c.has(field("argument", "word", static_name = ["-rf", "-fr", "-r", "-R"]), s.has(child("simple-expansion").first(), child("string-content").has(child("string-content-lex", matches = r"^/")))).has(c.static_name.is_("rm")).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2115"]),
)
