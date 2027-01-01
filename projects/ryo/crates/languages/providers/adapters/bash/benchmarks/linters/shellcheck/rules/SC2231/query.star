load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast(["simple-expansion", "expansion"]).has(parent("concatenation").has(parent("for-statement"), child("word").has(child("word-lex", matches = r"[*?\[]")))),
    suppress = suppress(["SC2231"]),
)
