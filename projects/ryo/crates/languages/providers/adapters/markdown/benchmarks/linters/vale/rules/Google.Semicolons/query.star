load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(;)").no(ancestor("image")),
    suppress = suppress(["Google.Semicolons"]),
)
