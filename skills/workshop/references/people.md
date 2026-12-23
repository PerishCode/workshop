# People

The collaborator directory stores reusable profiles for routing and channel context.

```sh
workshop people set alice --name "Alice" --role qa --domain testing
workshop people set bob --add-domain platform --pronoun they/them
workshop people list --domain testing --query alice
workshop people show alice
workshop people remove alice
```

Creating a profile requires `--name`. Later `set` commands update only supplied fields. Use
`--domain` to replace domains, `--add-domain` to append unique domains, and
`--clear-domains` to empty the list.
