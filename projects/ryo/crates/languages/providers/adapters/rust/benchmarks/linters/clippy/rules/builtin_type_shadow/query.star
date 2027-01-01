def arm0():
    n = child("ident", matches = r"^(?:r#)?(?:bool|char|str|[iu](?:8|16|32|64|128|size)|f(?:16|32|64|128))$")
    return select.ast("type-param").has(field("name", "name").has(n)).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::builtin_type_shadow,clippy::style,clippy::all"),
)
