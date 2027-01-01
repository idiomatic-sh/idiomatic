QUERY = query(select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("errortoken"))
