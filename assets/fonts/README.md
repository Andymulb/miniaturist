# Typefaces for the name on the base

All four are under the SIL Open Font License 1.1, which allows commercial use. Each folder holds the font file and its licence. Rubik is used for the captions in pictures too.

| In the app | Typeface | Weight | Narrowest stroke | Narrowest counter | Needs no bolding from |
| --- | --- | --- | --- | --- | --- |
| Script | Pacifico | 400 | 0.046 | 0.065 | 8.6 mm |
| Sans | Rubik | 600 | 0.072 | 0.121 | 4.4 mm |
| Serif | Bitter | 700 | 0.060 | 0.122 | 5.3 mm |
| Round | Quicksand | 700 | 0.057 | 0.104 | 5.6 mm |

Strokes and counters (the closed space in letters such as a, e and o) are parts of the type size, measured over A–Z, a–z and 0–9 with the functions in `crates/figure/src/lettering/outline.rs`. The narrowest strokes are joints, such as the one between the stem and the bowl of an a. The last column is the height of capitals from which every stroke is 0.45 mm wide, as a 0.4 mm nozzle needs it. Smaller letters are made bolder by the app.

The files come unchanged from <https://github.com/google/fonts>, folders `ofl/pacifico`, `ofl/rubik`, `ofl/bitter` and `ofl/quicksand`. None is larger than 400 KB, so nothing had to be cut out. They have all letters of the Unicode blocks Latin-1 and Latin Extended-A that are in use today; only Pacifico lacks the Dutch Ĳ and ĳ. The tests of `miniaturist-figure` check this and the widths in the table.

"Bitter Pro" and "Quicksand" are reserved names. If you change one of these files, even if you only cut letters out, it has to get another name.
