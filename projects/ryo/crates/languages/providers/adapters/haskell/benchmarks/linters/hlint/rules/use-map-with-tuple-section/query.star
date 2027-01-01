load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    app = contains("apply").has(
        field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.zip")),
        field("argument", "parens").has(
            field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.repeat"))
        ),
    )
    return select.ast("haskell").has(
        child("pragma", static_name = "LANGUAGE").has(child("pragma-lex", matches = r"\bTupleSections\b")),
        app,
    ).emit(app)

QUERY = query(
    arm0(),
    suppress = suppress(["Use map with tuple-section"]),
)
