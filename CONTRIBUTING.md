# Contributing

Bug reports, missing Publisher features, documents and code are all welcome.

## Reporting

Search the [issues](https://github.com/AlienTechSoftware/pubcraft/issues) first. Say which version and system, the
steps from a new publication, what you expected and what happened. Take private things out of files and
pictures you attach. For a missing feature, say how Publisher does it.

Security problems go [elsewhere](SECURITY.md).

**Publisher files you may share are worth a lot**, above all from versions older than 2019: they show what
the [`.pub` reader](docs/pub-format.md) gets wrong. Make them
yourself, with made-up content, and add a PDF that Publisher exported from each.

## Changing something

1. Fork, and work on a branch such as `fix/tab-order`.
2. [README_DEV.md](README_DEV.md) sets you up. Read the hard rules in [AGENTS.md](AGENTS.md); they hold for
   people too. The first is **clean room**: never copy Microsoft's code, artwork, templates or fonts, and
   do not contribute if you have seen Publisher's source.
3. One branch, one change, with a test.
4. `cargo xtask ci` has to pass. Never skip a hook.
5. Open a pull request, fill in the form, and attach a picture of anything that looks different.

Code written with an AI's help is fine if you understand it, checked it and say so.

Everyone is expected to keep to the [code of conduct](CODE_OF_CONDUCT.md).
