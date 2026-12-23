# People

The collaborator directory stores reusable profiles for routing and channel context.

```sh
workshop people set alice --name "Alice" --nickname "ali" --role qa --domain testing --trust verified
workshop people set bob --add-domain platform --pronoun they/them --clear-nickname
workshop people list --domain testing --query alice
workshop people show alice
workshop people remove alice
```

Creating a profile requires `--name`. Later `set` commands update only supplied fields. Use
`--nickname` to set an independent nickname, `--clear-nickname` to remove it, `--domain` to
replace domains, `--add-domain` to append unique domains, and `--clear-domains` to empty the list.
`--trust <inferred|verified>` defaults to `verified` (or pass `--inferred`). Verified records
reject `inferred` updates to prevent automated writes from overwriting operator-curated fields.
