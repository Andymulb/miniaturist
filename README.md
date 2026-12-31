<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg" />
  <img src="assets/logo-light.svg" width="56" height="56" alt="" />
</picture>

# Miniaturist

**Turn one photo into a 3D figure to print, on your own Mac.** Free and open source, without an account.

![A photo of a penguin with spread flippers, the figure of it in full colour, and the same figure in black, white and pink filament](assets/pictures/penguin.jpg)

*Left the photo, then the figure in full colour and in three filaments, as the app shows them. Made by AI from this one photo.*

![The photo of the penguin, and beside it the printed figure on a wooden table, on a black base with the name Yuki in yellow](assets/pictures/printed.jpg)

*And printed: 5 cm high with its base, in black, white and yellow filament. The white looks bluish in the light from the window. The eyes, the chin line and parts of the white were coloured by hand in the app.*

**Measured, or marked as a guess.** Miniaturist compares every figure with the photo, shows where it may be too thin to print, and can strengthen it there. What it can't measure, it marks as a guess. You print in one colour, in up to 4 filaments, or in full colour through a print service.

[Watch the film (2 minutes)](https://andymulb.github.io/miniaturist/#film) · [Turn the example around in your browser](https://andymulb.github.io/miniaturist/) · [Install it](#install-it) · [Article on 3Druck.com](https://3druck.com/en/programs/miniaturist-free-mac-app-turns-a-photo-into-a-3d-figure-and-checks-it-for-areas-that-are-too-thin-16168282/) · [Deutsch](https://andymulb.github.io/miniaturist/de/) · [Legal notice (Impressum)](https://andymulb.github.io/miniaturist/legal.html)

![Photos of a dog, a rabbit, a gorilla and a quokka, and below each the figure of it in full colour](assets/pictures/animals.jpg)

*Other animals, also made by AI from one photo each. The drafts were chosen by hand.*

![The app shows a dog with rings around its four thin legs, and labels where the outline differs from the photo](assets/pictures/check.jpg)

*The check of the dog, only 40 mm high. What could break has a brown ring, what differs from the photo a red one. What the photo doesn't settle has a question mark.*

> **New.** The whole way works, from a photo to the print file. The limits of the checks are rules of thumb. If you print a figure, please [tell us how it went](https://github.com/Andymulb/miniaturist/issues/new/choose).

## What you need

- A Mac with an Apple chip and macOS 14 or newer.
- 16 GB of memory. **Nobody has tried it with 16 GB yet**: on a larger Mac, the AI model alone took up to 6 GB. If you have such a Mac, you would be the first: [tell us how it went](https://github.com/Andymulb/miniaturist/issues). A Mac with 8 GB can only work with 3D models that you have already.
- 12 GB of free disk space. The first time, Miniaturist loads its AI model, about 10 GB. Colours from the photo need 3.5 GB more, which it only loads if you want them.

## Install it

1. Copy this line:

   ```sh
   curl -fsSL https://github.com/Andymulb/miniaturist/releases/latest/download/install.sh | sh
   ```

2. Open Terminal: press Command and Space, type "Terminal" and press Return.
3. Paste the line with Command and V, and press Return. Miniaturist then opens in your browser.

It needs no administrator password. To open it again later, type `miniaturist` in a new Terminal window.

Terminal may say "Possible malware, Paste blocked", because the line comes from a web page. "Paste Anyway" goes on. [The script](scripts/install.sh) is short, so you can read it first. Don't load the archive by hand: macOS probably blocks it then, because Apple hasn't signed it.

- **Update:** the same line again. To hear of new versions, choose Watch, then Custom, then Releases on GitHub.
- **Remove:** `miniaturist uninstall`. Only your projects stay.

There is no package on crates.io, npm, PyPI or Homebrew. You can also [build it from source](docs/more.md#build-it-from-source).

## Use it

`miniaturist` opens the app in the browser, in English or German. Drop a photo there that shows the whole subject, or a 3D model that you have already.

1. **Photo and model.** Miniaturist cuts out the subject and makes three drafts. You choose one, and it gets finished.
2. **Check and repair.** It shows where the figure differs from the photo and where it could break, and suggests repairs.
3. **Base and name.** It stands the figure on a base, with a name if you like.
4. **Colours.** Any one colour, a few filaments, or full colour.
5. **Export.** A 3MF and an STL for your slicer, or a ZIP for a print service. Nothing is ordered.

On a Mac with an M4 Pro, three drafts took about 4 minutes and the finished model 1 to 5. Colours take a few minutes more.

## What it can't do

- **One photo shows one side.** The rest is made up by an AI model: its shape, its colours, and all depth. The app compares outlines, so it can't judge a face either.
- **Some drafts are bad:** 14 of 81 of animals and things in our trials. Count legs, ears and tails, from behind too. If none is good, make three more.
- **People work, but don't become lifelike.** Faces keep their main features, and fingers grow together. [What we tried](docs/more.md#photos-of-people)
- **Soft fur gets patchy** with few filaments.
- **No nudity.** A small check refuses photos that seem to show it. There is no switch for it, and it stores and reports nothing.

**How often does it find a fault?** On 156 computer-made photos with known faults, it found 96 % of the parts that were 3 mm too short on a figure of 7 cm and could be seen in the outline, and 70 % of those that were 2 mm too short. It raised a false alarm for 7 % of the figures without a fault. [More about that](docs/more.md#how-well-it-compares)

## With AI agents, or without a mouse

```sh
miniaturist connect claude    # lets Claude Code do all of this, "codex" is for Codex
miniaturist help              # shows what the command line can do
```

Then ask your agent, for example: "Make a 7 cm figure from luna.jpg with Miniaturist, and tell me whether I can print it." It has to ask you before it exports, deletes for good or loads the AI model. This protects against mistakes. An agent that may run any command on your Mac could get around it.

[docs/more.md](docs/more.md) shows the most useful commands, and how other computers in your network can use the app.

## Your photos and you

- Your photos stay on your computer. If an agent looks at pictures of them, they go to the company that runs it. The program connects to GitHub to install, and to Hugging Face to load the AI model. Both see your IP address. There is no account and no tracking.
- Only use photos that you may use, and ask people before you make a figure of them.
- The checks measure the file. They don't promise a good print, so look at the preview of your slicer. The figures aren't meant as toys, for food, or for anything that has to be safe. Whoever sells figures is responsible for them.

## How it's made

Most of the code was written by AI agents, directed by a person. [docs/design.md](docs/design.md) explains how the parts fit together. This is a private project.

Something doesn't work, or you have printed a figure? [Tell us](https://github.com/Andymulb/miniaturist/issues/new/choose). If you want to help, read [CONTRIBUTING.md](CONTRIBUTING.md) first. For a security hole, see [SECURITY.md](SECURITY.md).

## Licence and pictures

[Apache License 2.0](LICENSE), without any warranty as far as the law allows. The name and the logo are not part of it, see [TRADEMARK.md](TRADEMARK.md), nor are the photos, the figures made from them and the films, see below. `miniaturist licences` shows the licences of everything that comes along.

**Built with DINOv3.** The AI model includes DINOv3 by Meta. By loading it, you accept [its licence](assets/dinov3-licence.md), which doesn't allow its use for weapons, military, nuclear or espionage purposes.

The photos are from Wikimedia Commons, cut to size:

- Penguin: [Chinstrap penguin on Barrientos Island](https://commons.wikimedia.org/wiki/File%3A2019-03-03_Chinstrap_penguin_on_Barrientos_Island,_Antarctica.jpg) by Gordon Leggett, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
- Dog: [Beagle-Harrier2](https://commons.wikimedia.org/wiki/File%3ABeagle-Harrier2.JPG) by Grzes1966, CC0
- Rabbit: [White rabbit with blue eyes on a rock](https://commons.wikimedia.org/wiki/File%3AWhite_rabbit_with_blue_eyes_on_a_rock.jpg) by Joselodos, CC0
- Gorilla: [Gorilla gorilla gorilla 01](https://commons.wikimedia.org/wiki/File%3AGorilla_gorilla_gorilla_01.jpg) by H. Zell, [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/)
- Quokka: [Quokka – Happy Local](https://commons.wikimedia.org/wiki/File%3AQuokka_-_Happy_Local_-_panoramio.jpg) by Craig L Whiteside, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)

AI turned them into the figures. The figures of the penguin (with its 3D data in `site/example`) and the gorilla, and all pictures that show them, are under the licence of their photo. The films are under CC BY-SA 4.0. The figures of the dog, the rabbit and the quokka are CC0, as far as we have any rights in them.
