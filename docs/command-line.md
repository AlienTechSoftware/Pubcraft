# The command line

`pubcraft-cli` does without a window what the program does with one.

```bash
cargo install --path crates/cli     # or take it from a release
pubcraft-cli help
```

| To | Run |
|---|---|
| Start from a template | `pubcraft-cli new event-flyer fair.pubx` |
| See what is in a file | `pubcraft-cli outline fair.pubx` |
| Find problems | `pubcraft-cli check fair.pubx` (fails when there is a warning) |
| Export | `pubcraft-cli export fair.pubx fair.pdf` |
| Change something | `pubcraft-cli run fair.pubx design.colors scheme=Bluebird --save` |
| Change several things | `pubcraft-cli run fair.pubx page.add + insert.shape shape=star5 --save-as new.pubx` |
| Run a script | `pubcraft-cli script fair.pubx --save < steps.jsonl` |
| Ask a running window | `pubcraft-cli window 5000 ui.inspect` ([more](control-protocol.md)) |
| Serve an assistant | `pubcraft-cli mcp` ([more](mcp.md)) |

Every command and its parameters is in [commands.md](commands.md), and in
`pubcraft-cli commands page.add`. Nothing is saved without `--save` or `--save-as`, and `--save-as`
does not write over a file without `--overwrite`.

[Making publications from a script](how-to/use-a-script.md) has a whole example.
