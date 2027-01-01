load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    select.ast("binary-expression", op = ["==", "===", "!=", "!=="]).has(child(["object-expression", "array-expression"]).no(child())).no(child("punctuator", text = "(")),
    suppress = suppress(["bad-object-literal-comparison"]),
)
