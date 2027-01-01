QUERY = query(
    select.ast("comment", matches = r"(?:^|[ \t`(=\x22'])(?:/workspaces|/tmp/|/home/|/Users/)"),
)
