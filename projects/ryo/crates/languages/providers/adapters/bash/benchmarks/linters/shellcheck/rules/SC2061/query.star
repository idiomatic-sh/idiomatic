load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    pat = field("argument", "word")
    return select.ast("command", static_name = "find").has(
        pat.has(
            child("word-lex", matches = r"[*?]"),
            prior("word", static_name = ["-name", "-iname", "-path", "-ipath", "-wholename"]),
        )
    ).emit(pat)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2061"]),
)
