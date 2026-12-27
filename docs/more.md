# More about Miniaturist

What the [README](../README.md) has no room for.

## The command line

```sh
miniaturist new Luna luna.jpg            # starts a project with a photo
miniaturist drafts                       # makes 3 drafts of a 3D model, with pictures; --more makes 3 others
miniaturist finish 2                     # makes the finished 3D model from draft 2
miniaturist look                         # shows the figure
miniaturist compare                      # does it match the photo?
miniaturist check                        # can it be printed?
miniaturist repair fix                   # carries out every repair that check suggests
miniaturist base --name Luna             # puts the name on the base
miniaturist colours --figure photo --full        # gives it all colours of the photo, for a print service
miniaturist colours --figure photo --full false  # gets near them with up to 4 filaments
miniaturist undo                         # takes back the last change
miniaturist export                       # writes the files and a picture
```

If you have a 3D model already, name it as well, as in `miniaturist new Luna luna.glb luna.jpg`, and leave out the drafts. `miniaturist help` lists all commands, and `miniaturist help base`, for example, all choices of one.

Agents ask before they export, delete for good or load the AI model. `miniaturist full-control on` lets them do that on their own.

## On other computers

Miniaturist can run on the strongest computer in a workshop or a household, and the others use it in their browser. Switch on "Use in the network" in the menu, or type `miniaturist network on`. Both show an address and a password for the other computers, which need nothing else.

- macOS may ask on the computer with Miniaturist whether it may accept incoming connections. Allow it there.
- The connection isn't encrypted, so only do this in a network you trust. Whoever has the password can see, change and delete all projects, and answer the questions of AI agents.
- The computer with Miniaturist has to be awake. After a restart, open the program there once.

## Where things are

| | |
|---|---|
| Projects | `~/Miniaturist`, or the folder that `MINIATURIST_HOME` names |
| AI model | `~/Library/Application Support/Miniaturist/model`, or the folder that `MINIATURIST_MODEL` names |
| Program | `~/.local/bin/miniaturist` |

`miniaturist uninstall` removes the program and the AI model, and leaves the projects.

## How well it compares

Measured on 23 December 2026, on 156 computer-made photos the program had never seen, with figures 7 cm high. Their faults are known exactly and can be seen in the outline:

| | |
|---|---|
| Found, of all parts that were 3 mm too short | 96 % |
| Found, of all parts that were 2 mm too short | 70 % |
| False alarms, of all figures without a fault | 7 % |

Most mistakes were where the subject touches the ground: 12 of the 16 missed parts and 16 of the 22 false alarms. There a photo hardly shows where a foot ends, so look twice.

With 22 real photos of six museum pieces and a scan of each, it did as well: it found 30 of 31 tips that were 3 mm too short, with one false alarm in 48 comparisons with 16 of these photos. It often doesn't notice a mirrored figure: 9 of 22 mirrored scans still matched their photo. And these were calm studio photos and nearly perfect scans. A pet with long fur in a living room is harder.

The program compares outlines. So one photo says nothing about depth, nor about what lies inside the outline, such as the face. The photo has to show the whole subject, at least 250 pixels long.

## Photos of people

We took five well-known portraits the whole way, but printed none. Faces keep their main features and don't become lifelike, fingers grow together, and of glasses only a ridge stays. A bust shows more of a face than a standing figure. In 7 of 21 drafts something was badly wrong, such as a missing back, so look from behind.

The check for nudity refused none of 52 harmless photos of people, 18 of them in swimwear or bare-chested. But it refused one of three drawings, although the woman in it was fully clothed.

## Build it from source

This needs Rust 1.95 or newer, Node 22.12 or newer and Apple's command line tools (`xcode-select --install`).

```sh
git clone https://github.com/Andymulb/miniaturist.git && cd miniaturist
(cd web && npm ci && npm run build)                       # makes the app for the browser
cargo install --path crates/miniaturist --root ~/.local   # packs it into ~/.local/bin/miniaturist
```

On a Mac with an M4 Pro, that took 22 seconds for the first part and a minute and a half for the second, with 1.9 GB of downloads and build files. Cargo says so if `~/.local/bin` isn't in your PATH yet. `git pull` and the last two lines update it.

The program also compiles for Linux, but nobody has tried it there, and it can't cut out photos by itself. Only a release has the complete list of licences of the Rust libraries.
