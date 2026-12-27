use miniaturist_figure::{Method, Piece, Spot};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    Colour, ColourName,
    difference::{difference, lab},
};

/// So many colours one print has at most, with base and name.
pub const MOST_FILAMENTS: usize = 4;

/// What a person has decided about the colours of a figure. Preset is one colour for everything, whichever is in the
/// printer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Colours {
    /// Where the colours of the figure come from.
    pub figure: Source,
    /// The filaments of the figure. `None` leaves them open: then the app suggests some. A figure in one colour has at most one.
    #[serde(default)]
    pub filaments: Option<Vec<Colour>>,
    /// The filaments that the person had when they last left the choice to the app. It suggests only these, so that a list
    /// that changes later doesn't change the figure. Empty means that they had not said it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owned: Vec<Colour>,
    /// The colour of the base, or `None` for automatic: like the figure, the lightest of its filaments, or a light grey if it
    /// has all its colours.
    #[serde(default)]
    pub base: Option<Colour>,
    /// The same for the name: like the figure, the darkest of its filaments, or nearly black.
    #[serde(default)]
    pub name: Option<Colour>,
    /// So many times as much light the figure has in full colour. `None` leaves it as it is, which is the tone of the photo for
    /// colours that come from one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f32>,
    /// Places that a person has coloured by hand. The later one counts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<Place>,
}

/// A place on the figure with a colour that a person has chosen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// Relative to the height, like the spot of a repair, so that it stays where it is at any height.
    pub at: Spot,
    /// How large a round dot is across, relative to the height as well. `None` means the whole marking that lies there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// Its colour.
    pub colour: Colour,
}

/// Where the colours of a figure come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// It has a single colour.
    #[default]
    One,
    /// The raw model has colours, and the figure gets them.
    Model,
    /// The app has made colours for the raw model from the photo that this was made from. There can be several attempts, and
    /// this is the number of one.
    Photo(u8),
}

/// The filaments of a print, and what each of them is for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Filaments {
    /// Their colours in the order of their numbers. The first one is filament 1. `None` is any colour.
    pub colours: Vec<Option<Colour>>,
    /// So many of them, the first ones, are spread over the figure.
    of_figure: usize,
    /// The place in the list for the base and the name.
    base: usize,
    name: usize,
    /// Whether nobody has chosen a colour for the base or for the name, so that it is one of the figure.
    follow: [bool; 2],
    /// The same for each place coloured by hand.
    places: Vec<usize>,
    /// Those that were meant for the figure, but that nothing is printed with, see [`Self::only`].
    unused: Vec<Colour>,
}

impl Colours {
    /// Whether nobody has decided anything yet.
    pub fn is_preset(&self) -> bool {
        *self == Self::default()
    }

    /// Changes where the colours of the figure come from. Filaments for a single colour and for several have nothing to do with
    /// each other, and places by hand and the brightness correct only what was there.
    pub fn take_from(&mut self, source: Source) {
        if self.figure == source {
            return;
        }
        if (self.figure == Source::One) != (source == Source::One) {
            self.filaments = None;
            self.owned.clear();
        }
        self.places.clear();
        self.brightness = None;
        self.figure = source;
    }

    /// Whether the figure is printed with a few filaments in the colours of its source.
    pub fn is_split(&self, method: Method) -> bool {
        self.figure != Source::One && method != Method::PrintService
    }

    /// Whether the figure gets all colours of its source. Only a print service can print them.
    pub fn is_full(&self, method: Method) -> bool {
        self.figure != Source::One && method == Method::PrintService
    }

    /// The colours of base and name beside a figure with all its colours.
    pub fn beside_full(&self) -> [Colour; 2] {
        const BASE: Colour = Colour([0xCD, 0xCB, 0xC5]);
        const NAME: Colour = Colour([0x28; 3]);
        [self.base.unwrap_or(BASE), self.name.unwrap_or(NAME)]
    }

    /// The filaments among which the app chooses those of the figure.
    pub fn to_choose_from(&self) -> Vec<Colour> {
        if self.owned.is_empty() {
            return ColourName::ALL.map(ColourName::colour).into();
        }
        self.owned.clone()
    }

    /// The colours that a person has chosen besides those of the figure. A base or a name that isn't there needs none.
    pub fn others(&self, has_base: bool, has_name: bool) -> Vec<Colour> {
        let places = self.places.iter().map(|place| place.colour);
        let base = self.base.filter(|_| has_base);
        places.chain(base).chain(self.name.filter(|_| has_name)).collect()
    }

    /// The filaments that these colours need for a print with a few of them. `suggested` holds those of the figure if nobody
    /// has chosen any.
    pub fn filaments(&self, suggested: &[Colour], has_base: bool, has_name: bool) -> Filaments {
        let chosen = self.filaments.as_deref().unwrap_or(suggested);
        let is_one = self.figure == Source::One;
        let mut colours: Vec<_> = chosen.iter().copied().map(Some).collect();
        colours.truncate(if is_one { 1 } else { MOST_FILAMENTS });
        if colours.is_empty() {
            colours.push(None);
        }
        let of_figure = colours.len();
        let [lightest, darkest] = lightest_and_darkest(&colours);

        // What was chosen for a print service, or for a base that is back again, can be too much. Then the nearest one has to do.
        let mut add = |colour: Colour| {
            let far = |it: &usize| colours[*it].map_or(f32::MAX, |it| difference(lab(it), lab(colour)));
            let nearest = (0..colours.len()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0);
            if colours[nearest] == Some(colour) || colours.len() == MOST_FILAMENTS {
                return nearest;
            }
            colours.push(Some(colour));
            colours.len() - 1
        };
        let places = if is_one { &[][..] } else { &self.places };
        let places = places.iter().map(|it| add(it.colour)).collect();
        let (chosen_base, chosen_name) = (self.base.filter(|_| has_base), self.name.filter(|_| has_name));
        let follow = [chosen_base.is_none(), chosen_name.is_none()];
        let base = chosen_base.map_or(lightest, &mut add);
        let name = chosen_name.map_or(darkest, add);
        Filaments { colours, of_figure, base, name, follow, places, unused: Vec::new() }
    }
}

/// The places in the list of white and black, or of what comes nearest to them.
fn lightest_and_darkest(colours: &[Option<Colour>]) -> [usize; 2] {
    let light = |place: &usize| colours[*place].map_or(0.0, |colour| lab(colour).x);
    let places = || 0..colours.len();
    let lightest = places().max_by(|a, b| light(a).total_cmp(&light(b)));
    let darkest = places().min_by(|a, b| light(a).total_cmp(&light(b)));
    [lightest, darkest].map(Option::unwrap_or_default)
}

impl Filaments {
    /// Whether it is left to the person at the printer which single filament they take.
    pub fn is_open(&self) -> bool {
        self.colours == [None]
    }

    /// The place in the list of the filament for a piece. For a figure with several, it is the first one.
    pub fn of(&self, piece: Piece) -> usize {
        match piece {
            Piece::Figure => 0,
            Piece::Base => self.base,
            Piece::Name => self.name,
        }
    }

    /// Those that are spread over the figure.
    pub fn of_figure(&self) -> &[Option<Colour>] {
        &self.colours[..self.of_figure]
    }

    /// The place in the list of the filament for each place coloured by hand.
    pub fn of_places(&self) -> &[usize] {
        &self.places
    }

    /// Those that were meant for the figure, but that nothing is printed with. No area of it comes near enough to them.
    pub fn unused(&self) -> &[Colour] {
        &self.unused
    }

    /// The list without those of the figure that it doesn't use. `is_used` holds one value for each. Places by hand keep
    /// theirs, and so do base and name if somebody has chosen one for them. Also returns the new place in the list of each.
    pub(crate) fn only(&self, is_used: &[bool]) -> (Self, Vec<usize>) {
        let [is_base_free, is_name_free] = self.follow;
        let is_beside = |it: usize| {
            (!is_base_free && it == self.base)
                || (!is_name_free && it == self.name)
                || self.places.contains(&it)
        };
        let stays = |it: &usize| *it >= self.of_figure || is_used[*it] || is_beside(*it);
        let kept: Vec<usize> = (0..self.colours.len()).filter(stays).collect();
        let colours: Vec<_> = kept.iter().map(|&it| self.colours[it]).collect();
        let of_figure = kept.iter().filter(|it| **it < self.of_figure).count();
        let [lightest, darkest] = lightest_and_darkest(&colours[..of_figure]);
        let now = |old: usize| {
            // Only a base or a name that follows the figure can have one that is gone.
            let other = if old == self.base { lightest } else { darkest };
            kept.iter().position(|&it| it == old).unwrap_or(other)
        };
        let filaments = Self {
            colours,
            of_figure,
            base: now(self.base),
            name: now(self.name),
            follow: self.follow,
            places: self.places.iter().map(|&it| now(it)).collect(),
            unused: (0..self.of_figure).filter(|it| !stays(it)).filter_map(|it| self.colours[it]).collect(),
        };
        (filaments, (0..self.colours.len()).map(now).collect())
    }

    /// How the filaments look on a screen and in a file. Any colour is a light grey, or another plain colour if that one is
    /// in use: slicers would take two of the same colour for one filament.
    pub fn shown(&self) -> Vec<Colour> {
        let is_free = |name: &ColourName| !self.colours.contains(&Some(name.colour()));
        let plain = [ColourName::LightGrey, ColourName::White, ColourName::Grey, ColourName::Ivory];
        let any = plain.into_iter().find(is_free).unwrap_or(ColourName::LightGrey).colour();
        self.colours.iter().map(|colour| colour.unwrap_or(any)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Option<Colour> = Some(ColourName::Black.colour());
    const WHITE: Option<Colour> = Some(ColourName::White.colour());

    fn numbers(filaments: &Filaments) -> [usize; 3] {
        [Piece::Figure, Piece::Base, Piece::Name].map(|piece| filaments.of(piece))
    }

    #[test]
    fn base_and_name_follow_the_figure_until_they_have_a_colour() {
        let mut colours = Colours::default();
        let filaments = colours.filaments(&[], true, true);
        assert_eq!((filaments.colours.clone(), numbers(&filaments)), (vec![None], [0, 0, 0]));
        colours.name = BLACK;
        let filaments = colours.filaments(&[], true, true);
        assert_eq!((filaments.colours.clone(), numbers(&filaments)), (vec![None, BLACK], [0, 0, 1]));
        colours.base = BLACK;
        assert_eq!(numbers(&colours.filaments(&[], true, true)), [0, 1, 1]);
        colours.base = WHITE;
        let filaments = colours.filaments(&[], true, true);
        assert_eq!((filaments.colours.clone(), numbers(&filaments)), (vec![None, WHITE, BLACK], [0, 1, 2]));
        // What isn't there needs no filament.
        assert_eq!(colours.filaments(&[], true, false).colours, [None, WHITE]);
        assert_eq!(colours.filaments(&[], false, false).colours, [None]);
        colours.filaments = Some(vec![ColourName::White.colour()]);
        let filaments = colours.filaments(&[], true, true);
        assert_eq!((filaments.colours.clone(), numbers(&filaments)), (vec![WHITE, BLACK], [0, 0, 1]));
    }

    #[test]
    fn any_colour_never_looks_like_a_chosen_one() {
        let grey = ColourName::LightGrey.colour();
        assert_eq!(Colours::default().filaments(&[], true, true).shown(), [grey]);
        let colours = Colours { base: Some(grey), name: WHITE, ..Colours::default() };
        let shown = colours.filaments(&[], true, true).shown();
        assert_eq!(shown, [ColourName::Grey.colour(), grey, ColourName::White.colour()]);
    }

    #[test]
    fn only_a_print_service_prints_all_colours() {
        let colours = Colours { figure: Source::Model, name: WHITE, ..Colours::default() };
        assert!(colours.is_full(Method::PrintService) && !colours.is_full(Method::Filament04));
        assert!(!Colours::default().is_full(Method::PrintService));
        assert_eq!(colours.beside_full().map(|colour| colour.to_string()), ["#CDCBC5", "#F0EEE8"]);
        assert!(colours.is_split(Method::Filament04) && !colours.is_split(Method::PrintService));
        assert!(!Colours::default().is_split(Method::Filament04));
    }

    #[test]
    fn a_figure_in_several_filaments_lends_them_to_base_and_name() {
        let [beige, brown, red] =
            [ColourName::Beige, ColourName::Brown, ColourName::Red].map(ColourName::colour);
        let suggested = [brown, beige];
        let mut colours = Colours { figure: Source::Photo(0), ..Colours::default() };
        let told = |colours: &Colours| {
            let filaments = colours.filaments(&suggested, true, true);
            let of = numbers(&filaments);
            (filaments.colours.iter().flatten().copied().collect::<Vec<_>>(), of, filaments.places)
        };
        assert_eq!(told(&colours), (vec![brown, beige], [0, 1, 0], vec![]));
        // What a person chooses counts, and a colour that is there already needs no other filament.
        colours.filaments = Some(vec![beige, brown, ColourName::Black.colour()]);
        colours.name = Some(brown);
        assert_eq!(told(&colours).1, [0, 0, 1]);
        // Places come after the figure.
        let place = Place { at: Spot { x: 0.0, y: 0.0, z: 1.0 }, size: Some(0.02), colour: red };
        colours.places = vec![place, Place { colour: beige, ..place }];
        let (all, of, places) = told(&colours);
        assert_eq!((all.len(), all[3], of, places), (4, red, [0, 0, 1], vec![3, 0]));
        assert_eq!(colours.others(true, true), [red, beige, brown]);
        // A base that comes later can't make it more than a print has.
        colours.base = WHITE;
        assert_eq!((told(&colours).0.len(), told(&colours).1), (4, [0, 0, 1]));
        // With one colour, places don't count.
        colours.figure = Source::One;
        assert_eq!(told(&colours), (vec![beige, ColourName::White.colour(), brown], [0, 1, 2], vec![]));
    }

    #[test]
    fn what_nothing_is_printed_with_leaves_the_list() {
        let [beige, brown, red, white] =
            [ColourName::Beige, ColourName::Brown, ColourName::Red, ColourName::White]
                .map(ColourName::colour);
        let place = Place { at: Spot { x: 0.0, y: 0.0, z: 1.0 }, size: Some(0.02), colour: beige };
        let mut colours = Colours {
            figure: Source::Model,
            filaments: Some(vec![red, brown, beige]),
            places: vec![place],
            base: Some(white),
            ..Colours::default()
        };
        let all = colours.filaments(&[], true, true);
        let (used, now) = all.only(&[false, true, false, true]);
        // The place by hand still needs beige.
        assert_eq!(
            (used.colours.clone(), used.unused()),
            (vec![Some(brown), Some(beige), WHITE], &[red][..])
        );
        assert_eq!((numbers(&used), used.of_places(), used.of_figure().len()), ([0, 2, 0], &[1][..], 2));
        assert_eq!(now[1..], [0, 1, 2]);
        assert_eq!(all.only(&[true; 4]).0, all);
        // Without a colour of their own, base and name get one that the figure has.
        (colours.base, colours.filaments) = (None, Some(vec![brown, white, red]));
        colours.places.clear();
        let used = colours.filaments(&[], true, true).only(&[true, false, true]).0;
        assert_eq!((used.colours.clone(), used.unused()), (vec![Some(brown), Some(red)], &[white][..]));
        assert_eq!(numbers(&used), [0, 1, 0]);
    }

    #[test]
    fn is_kept_as_a_few_words() {
        let colours = Colours { name: BLACK, ..Colours::default() };
        let text = r##"{"figure":"one","filaments":null,"base":null,"name":"#262626"}"##;
        assert_eq!(serde_json::to_string(&colours).unwrap(), text);
        assert_eq!(serde_json::from_str::<Colours>(text).unwrap(), colours);
        let text = r##"{"figure":{"photo":1},"filaments":["#8B5A34"],"base":null,"name":null,"places":[{"at":{"x":0.25,"y":0.0,"z":0.5},"colour":"#262626"}]}"##;
        assert_eq!(serde_json::to_string(&serde_json::from_str::<Colours>(text).unwrap()).unwrap(), text);
    }
}
