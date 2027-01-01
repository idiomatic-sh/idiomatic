load("python/ruff/noqa-directives.star", "suppress")

QUERY = query(
    select.glob("**", executable = True).contents(capture = r"^()").no(child("comment", matches = r"^#!"), contains("*").has(child("comment", matches = r"^#!"))),
    suppress = suppress(["EXE002"]),
)
