# Helping

**Welcome at any time, without asking first:** reports of faults, results of prints (failed ones too), translations, and small corrections such as a typo or a broken link. [Tell us](https://github.com/Andymulb/miniaturist/issues/new/choose), in English or German. Small corrections can come as a pull request right away. Everybody can read it, so leave out photos of people and anything private.

**What helps most now** is in the [open issues](https://github.com/Andymulb/miniaturist/issues), above all a try on a Mac with 16 GB, and prints.

**Other code only after a yes.** First describe your idea in a blank issue. Miniaturist should stay simple, so the answer can also be no. If an issue marked "help wanted" asks for code, it has the yes already: write there that you are taking it. You may use AI, but you have to understand the code, answer questions about it yourself and be responsible for it.

This is a private project in my spare time, so an answer can take some days.

What you send is under the [Apache License 2.0](LICENSE), like the rest.

## Working on the code

[docs/more.md](docs/more.md#build-it-from-source) says how to build it, [docs/design.md](docs/design.md) how the parts fit together, [web/README.md](web/README.md) how the page works, and [CLAUDE.md](CLAUDE.md) has the rules for the code, for people and AI alike. These have to pass:

```sh
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd web && npm ci && npm test && npm run build)
```

On a Mac with an M4 Pro they take about 6 minutes, and the build takes 4.5 GB of disk space. You don't need the AI model for most of the work: drop any STL on the app.

New code needs a test. Don't add a library before we have talked about it: its licence has to be free, too.

## Translations

All texts of the app are in `web/src/texts`, about 700 short ones. You need Node, but no Rust and no Mac.

1. Copy the folder `en`, for example to `fr`.
2. Add the language to `web/src/texts/index.ts` in three places: the import, `LANGUAGES` and `LANGUAGE_NAMES`.
3. Translate the words between quotation marks and backticks, also those inside `${...}`, such as `"1 problem"`. Leave names such as `${mm}` and everything before a colon, such as `"close-hole":`, as they are. Address people informally.
4. Run `cd web && npm ci && npm test && npm run build`. The test names every longer text that is still in English.
5. Send it as a pull request. If you don't use git, attach the folder as a ZIP to a blank issue.

To see your texts in the app, you need a Mac with Miniaturist: [web/README.md](web/README.md) says how. Without one, send them anyway, and I'll look.

The typeface covers the languages of Western Europe. For others, ask first.
