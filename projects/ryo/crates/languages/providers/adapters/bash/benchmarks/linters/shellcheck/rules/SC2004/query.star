load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    [
        select.ast("simple-expansion").has(child("variable-name").has(child("variable-name-lex", matches = r"^[A-Za-z_]")), ancestor(["arithmetic-expansion", "c-style-for-statement"])),
        select.ast("simple-expansion").has(child("variable-name").has(child("variable-name-lex", matches = r"^[A-Za-z_]")), ancestor("test-command", static_name = "((")),
        select.ast("expansion").has(child("variable-name").has(child("variable-name-lex", matches = r"^[A-Za-z_]")), ancestor(["arithmetic-expansion", "c-style-for-statement"])).no(child("subscript"), child(["exp-op", "hash", "double-hash", "percent", "double-percent", "slash", "double-slash", "colon", "minus", "plus", "eq", "question"])),
    ],
    suppress = suppress(["SC2004"]),
)
