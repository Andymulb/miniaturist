# Helping

**Welcome at any time:** reports of faults, results of prints, and translations. [Open an issue](https://github.com/Andymulb/miniaturist/issues/new/choose). Everybody can read it, so leave out photos of people and anything private.

**Code only after a yes.** First describe your idea in an issue. Miniaturist should stay simple, so the answer can also be no. If it's a yes, send the code. You may use AI for it, but you have to understand it, answer questions about it yourself and be responsible for it.

What you send is under the [Apache License 2.0](LICENSE), like the rest.

## Working on the code

[docs/more.md](docs/more.md#build-it-from-source) says how to build it, [docs/design.md](docs/design.md) how the parts fit together, [web/README.md](web/README.md) how the page works, and [CLAUDE.md](CLAUDE.md) has the rules for the code, for people and AI alike. These have to pass:

```sh
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd web && npm ci && npm test && npm run build)
```

New code needs a test. Don't add a library before we have talked about it: its licence has to be free, too.

## Translations

All texts of the app are in `web/src/texts`, one folder for each language. Copy `en`, translate the texts, and say in the issue which language it is.
