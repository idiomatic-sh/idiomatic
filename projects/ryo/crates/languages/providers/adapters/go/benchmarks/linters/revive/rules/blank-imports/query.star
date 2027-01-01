load("go/revive/revive-directives.star", "suppress")

def unless_main():
    imp = contains("import-spec").has(field("name", "blank-identifier"))
    return select.ast("source-file").has(
        child("package-clause").has(child("package-identifier", text = "main")),
        imp,
    ).emit(imp)

QUERY = query(
    select.glob("**", exclude = ["*_test.go", "**/*_test.go"]).ast("import-spec").has(
        field("name", "blank-identifier")
    ).no(
        leading("comment"),
        next("comment"),
        next("whitespace", matches = not_(r"\n")).has(next("comment")),
        parent("import-declaration").has(next("comment")),
        parent("import-declaration").has(next("whitespace", matches = not_(r"\n")).has(next("comment"))),
    ),
    unless = unless_main(),
    suppress = suppress(["blank-imports"]),
)
