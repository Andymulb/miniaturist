# The web interface

What the engine shows in the browser: React, Tailwind, a few components of [shadcn](https://ui.shadcn.com) and plain three.js.

```sh
npm ci
npm run build     # checks the types and writes dist/, which cargo then packs into the program
npm test          # the logic: next step, words, files, meshes, cameras, outlines
npm run test:app  # run-throughs with the finished program, see below
npm run dev       # http://localhost:5173, for an engine that runs already, see below
```

To work on it, start an engine for a folder of its own and pass that folder on. The page then changes as you save:

```sh
export MINIATURIST_HOME=<folder>
miniaturist open
npm run dev
```

## How it is built

- **The engine decides, the page shows.** `src/engine.ts` has all types; `cargo test` writes it. Facts are numbers and codes. The page never reads an English sentence of the engine and never states a measurement of its own.
- **The connection:** `src/api.ts` runs operations and loads files, `src/live.ts` keeps asking `/api/now` while the page can be seen. Every change raises a number there, and the open project loads its facts again. So nothing is kept in two places, and a change by an agent appears by itself.
- **Another computer** in the network shows the same page: `useLive().isRemote`. It sends the password as its key. The page isn't a "secure context" there, so nothing that it shows may need `navigator.clipboard`, `getCoalescedEvents` and the like.
- **While somebody drags,** `POST /api/what-if` takes the same `operation` and `input` as `/api/run`, for `set_base` and `change_settings`, and answers with `WhatIf` without changing anything: at once, but after a start of the engine only in seconds. `trial.problems` is null until then, and `useStanding().isUnknown` says so. `facts.standing` has the same numbers for the present figure.
- **Stand, base and name** are the three parts of step 3, in `src/base/`. All of their changes go through a *trial* (`trial.ts`):
  - `bench.tryOut(attempt)` shows a change at once. The page draws it from its own guess (`pull.ts` for base and name, `pose.ts` for the figure), and the next answer of the engine corrects that. Words and problems come from the engine only.
  - `bench.settle()` sends it when the hand lets go: one pull, one step in the history. `bench.takeBack()` forgets it. That happens with Escape, with a second finger, and when an agent changes the figure meanwhile.
  - The stage keeps showing the trial until the figure that comes of it is loaded, so nothing jumps back in between.
  - `on-figure.tsx` holds what lies on the figure: marks at the feet, outlines and handles. The same values have fields, and tipping has sliders, so the keyboard can do all of it.
- **Colours** are step 4, in `src/colours/`. Its parts are the *pieces* figure, base and name; `bench.piece` says which is open, and a click on the figure opens another. What somebody has chosen is in `facts.chosen_colours`, what comes of it in `facts.colours`: the filaments with their numbers, and the cost. For a moment after a change, nobody has counted them yet. `bench.colours` and the figure on the mat then keep the last ones, so nothing jumps or turns grey.
  - `looks.tsx` has the choice on top for the figure: one colour, a few filaments or full colour. Each is one call of `set_colours`, with the print method in it. If the colours from the photo aren't made yet, the choice first offers to make them: that is the filled button then (`MakeColours`), and the way to step 5 stands below it.
  - The shape is loaded once. Another colour only brings one byte for each point, its filament (`loadDye` in `scene.ts`). The points are double where the pieces meet, so letters stay sharp.
  - A figure in several colours (`facts.colours.is_fine`) has a shape of its own, `/fine` instead of `/finished`: its triangles are small enough for a colour at each point. In a few filaments that is still one byte for each of them, and the shader draws smooth borders in between. In full colour (`facts.colours.full`) it is three bytes.
  - A click in the grid changes the list of filaments at once and doesn't wait for the engine, so the next click counts from there (`FigureFilaments`).
  - A click on a figure in several colours opens the place there (`spot.ts`, `spot-panel.tsx`). Until somebody chooses a colour for it, the figure shows in the colour of the page what would get it: the marking (`Stage.mark`) or a dot (`Stage.tint`).
  - In full colour there is a slider for the brightness instead of filaments (`brightness.tsx`). At 100 %, colours from the photo have its tone, which the engine sees to. It counts when the hand lets go.
  - `Stage.dye` gives the figure its colours, and the base and the name that are only being tried out as well. All steps but the second show them: beside them, the marks of the check would be hard to see.
  - Colours from the photo take minutes (`src/colours/from-photo.tsx`). The engine marks such work with `is_beside`, and `useBench()` tells of it in `colouring` and not in `working`, so everything else goes on. The circle of step 4 turns meanwhile, and step 5 says that the new colours aren't there yet. While somebody looks at the figure from a side that the photo doesn't show, the room says that its colours are a guess (`side.ts`).
  - `export` gets the id of the colours beside the one of the figure, so nobody exports others than those on the screen.
- **The address** is `#/project/step`, `#/project/drafts` for the choice of another draft, or `#work=…` for the question of an agent.
- **An open project** is a bench: `useBench()` in `src/project/bench.ts` gives every part the facts and all that one can do. `change(operation, input)` runs an operation, shows its progress and says why it failed.
- **The filled button:** the engine decides what makes sense next (`next.rs`). `whatNext` in `src/next.ts` turns that into the button for the open step.
- **Words** stand in `src/texts/en/` and `src/texts/de/`, one file for each area, with the same keys. `useTexts()` gives them, along with `mm`, `degrees` and `when`, which write numbers and times as the language does.
- **A field** keeps what somebody types, even if an agent changes the same value meanwhile. `useDraft` in `src/parts/draft.ts` decides what stays.
- **Agents:** `src/agents/`. Their questions come with `useLive().now.works`; `changes.ts` finds what the person hasn't seen yet and where it is. A key never answers a question, and a button answers only after it has been there for a moment.
- **From a photo to a 3D model:** `src/drafts/`. As long as a project has no 3D model, or at `#/project/drafts`, `ModelPanel` takes the place of the steps, and `DraftsRoom` lies over the figure's room. The answers, the views and the history wait until it is over.
  - **The operations don't ask a person again.** Whoever calls one while `now.ai_model.to_load_bytes` is above 0 shows `Terms`, the size and the licence, next to the button.
  - Drafts are made beside everything else, so `bench.working` leaves them out and `bench.drafts` has them. The page follows this work by itself with `wait`, also after somebody has reloaded it, so its failures reach whoever is there.
  - Times come from `now.ai_model` and `progress`. While nobody has measured them on this computer, the page names none.
  - A draft's shape has the format of the figures. It is one unit high, so `StageView` draws it `raw`, without the scale and the mat. All drafts in sight turn together (`together.ts`); zoom and shift stay with each.
- **A step** is a `StepBody` and a `Foot`. `Foot` shows failures, progress and the filled button, or its `children` instead of the button.
- **3D:** `src/stage/`. `Stage` is the class that draws, `StageView` puts it into a page, `Ring`, `Pin`, `Mark` and `Handle` keep to a place on the figure. `preview.ts` draws a base and its letters where they would be, and hides those of the finished figure. What `gripAt` finds under a mouse or a finger is pulled, and anything else turns the view. Nothing outside of this folder knows three.js.
- **The cut-out** is painted on an `Easel`, `src/photo/easel.ts`, a flat canvas with a brush. It keeps the strokes as a list, so that each can be undone, and works in pixels of the engine's cut-out, which has at most 2048 of them on its longest side.
- **The look:** `src/frame.tsx` is the layout of the window, `src/look.css` has the typeface and the colours, `src/index.css` the sizes. Light and dark follow the system.
- **On a phone** nothing is built twice: below 720 px of width, the same parts lie on top of each other, the figure above its steps. Four variants in `index.css` do that: `narrow` for a phone held upright, `tight` for that and for one on its side, `touch` for whatever a finger has to hit (44 px, set in the components of shadcn), and `short` for low windows. Two fingers move and zoom the picture, see `src/stage/fingers.ts`.

## Run-throughs

`e2e/run-throughs.ts` goes through the whole app in the Chrome that is installed: a new person from the photo to the figure, another draft and more of them, drafts that turn together, one with a loose piece, everything that goes wrong on that way, a photo that shows nothing, somebody with a 3D model, one who brings it later, a 3D model that gives no figure, an agent's question, one about the AI model, an agent that takes the 3D model out, an agent that changes the figure at the same moment, a new figure that somebody doesn't wait for, a killed program, an update, a repair with undo, a thin ear, a base that is pulled right after a start of the engine, a close look before the next step, the whole figure in the last two steps, another computer in the network with a 3D model and with a photo, two names in a row, the keyboard alone, an animal with short front legs that stands and is tipped, base and name pulled and typed, base and name in colours of their own, a figure in a few filaments, colours from the photo right away and later, and on a phone while they are made, an agent that asks for them, a 3D model with colours in all three looks, one without any, the filaments that somebody has, a colour from an agent, every step on a phone, one and two fingers, a swipe over a slider, and German. Each one starts the real program, built with `cargo build --release` after `npm run build`, with a folder of its own, and drops a made-up animal on it. Together they take about two minutes. No test loads or runs the AI model: `e2e/helper.mjs` stands in for the process that does, see `App.pretendAi`.

## The project page

`../site` is the page about the project, for the web: plain HTML in English and German and the app's own stage. Its example is a real project of the app, made smaller. Without JavaScript or 3D, the same steps have pictures.

```sh
npx vite --config site.config.ts                 # to work on it
npm run site                                     # writes ../site/dist
npx --no-install playwright test site.ts         # clicks through it, part of npm run test:app as well
npm run site:pictures                            # draws its pictures again, after a new example or a new look
../scripts/page.sh                               # for publishing: stops while the legal notice has gaps
```

- **The words** stand in `index.html` and `de/index.html`, with the same parts in the same order. `site.test.ts` compares them, and the numbers in them with those of the example.
- **Another example:** the top of `../site/make-example.ts` says how. `packed.ts` is the small format of its figures.
- **The page loads nothing from elsewhere.** Its Content-Security-Policy forbids it, and `page.sh` looks for it once more.

## Adding things

- **A component:** `npx shadcn@4.24.1 add dialog`. It may add packages, such as `shadcn` itself; take out what `src/` doesn't import, and give its focus ring the full colour, `ring-ring` instead of `ring-ring/50`. `src/shadcn.css` holds the few lines of that package which the components need.
- **A package:** its licence has to allow commercial use. Install scripts are off, see `.npmrc`. The build collects the licences of all code that it contains in `dist/licenses/libraries.md`. The program shows them together with all others, see `licences()` in `crates/engine/src/interface.rs`. For styles and copied code, which no tool finds, add a line to `assets/licences.txt`.
- **A letter:** `src/fonts/rubik.woff2` holds only what English and German need: U+0020 to 007E, U+00A0 to 00FF and `ẞŒœ–—‘’‚“”„…•‹›−×÷≤≥→←↑↓€`, in the weights 400 to 600. It was cut from Google's variable Rubik with the npm package `subset-font`. `pacifico.woff2` holds the same letters. Step 3 also shows Bitter and Quicksand from `assets/fonts/`, unchanged, because their names are reserved.
