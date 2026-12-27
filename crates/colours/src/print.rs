use miniaturist_figure::{Method, Piece};
use miniaturist_geometry::{Mesh, glam::Vec3, picture::Paint};
use rayon::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    Colour, Filaments, Marked, areas,
    cut::{Cut, Shares, cut},
    layers,
    net::Net,
    shades,
};

/// The borders between filaments are drawn again over so many mm, so that they are smooth.
const SMOOTH: f32 = 0.3;
/// Over so many mm, the edge of a round dot goes from one colour to the other.
const EDGE: f32 = 0.4;

/// Which filament each bit of a finished figure is printed with.
#[derive(Clone, Debug)]
pub struct Print {
    /// The place in the list of filaments for each triangle of the surface, see [`Self::mesh`].
    pub triangles: Vec<u8>,
    /// The list of filaments, without those of the figure that nothing is printed with.
    pub filaments: Filaments,
    /// How each of them looks, in sRGB.
    pub shown: Vec<[u8; 3]>,
    /// What comes of it.
    pub spread: Spread,
    /// Set if the figure itself has several filaments.
    split: Option<Split>,
}

/// A figure whose triangles are cut along the borders between its filaments.
#[derive(Clone, Debug)]
struct Split {
    mesh: Mesh,
    /// The filament of each point of the fine surface.
    points: Vec<u8>,
}

/// A place in mm on a finished figure that a person has coloured by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spotted {
    /// Where it is.
    pub at: Vec3,
    /// How large a round dot is across. `None` means the whole marking.
    pub size_mm: Option<f32>,
}

/// How the filaments are spread over a figure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    /// How much of the figure each filament gets, from 0 to 1. Base and name don't count.
    pub shares: Vec<f32>,
    /// How often a printer with one nozzle changes the filament. `None` for a print service.
    pub changes: Option<usize>,
}

/// What it roughly costs to change the filament, on a printer with one nozzle that throws the rest away.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Cost {
    /// How often. From 100 on, tens.
    pub changes: u32,
    /// How much longer the print takes, in minutes: steps of 5, or whole hours from the first one on.
    pub minutes: u32,
    /// How much more filament it needs, in steps of 10 g. Left out below an hour, where it is little.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grams: Option<u32>,
}

impl Print {
    /// A figure in one filament. Gives each triangle the one of its piece. `pieces` holds one value for each triangle of the
    /// finished figure.
    pub fn new(mesh: &Mesh, pieces: &[Piece], filaments: &Filaments, method: Method) -> Self {
        let mut triangles: Vec<u8> = pieces.par_iter().map(|&piece| filaments.of(piece) as u8).collect();
        let spread = match filaments.colours.len() {
            1 => Spread::single(method),
            count => Spread::tidied(mesh, pieces, |_| false, &mut triangles, count, method),
        };
        Self { triangles, filaments: filaments.clone(), shown: shown(filaments), spread, split: None }
    }

    /// A figure in several filaments. `places` are those of [`Filaments::of_places`].
    pub fn split(marked: &Marked, filaments: &Filaments, places: &[Spotted], method: Method) -> Self {
        let fine = &marked.fine;
        let given = Given::new(marked, filaments, places);
        let Cut { mesh, like } = cut(fine, &given.filaments, &given.shares);
        let mut triangles: Vec<u8> = like.par_iter().map(|&point| given.filaments[point as usize]).collect();
        let pieces: Vec<Piece> = like.par_iter().map(|&point| fine.pieces[point as usize]).collect();
        let is_by_hand = |triangle: usize| given.is_by_hand[like[triangle] as usize];
        let count = filaments.colours.len();
        let mut spread = Spread::tidied(&mesh, &pieces, is_by_hand, &mut triangles, count, method);

        // Points side by side with the same filament are in the same area, so one of them tells the new one of the others.
        let mut points = vec![None; given.filaments.len()];
        like.iter().zip(&triangles).for_each(|(&point, &filament)| points[point as usize] = Some(filament));
        for triangle in &fine.mesh.triangles {
            let corners = triangle.map(|point| point as usize);
            let known = corners.map(|corner| (given.filaments[corner], points[corner]));
            for corner in corners {
                let same = known.iter().filter(|(before, _)| *before == given.filaments[corner]);
                points[corner] = points[corner].or(same.filter_map(|(_, now)| *now).next());
            }
        }
        // A point that lost its whole area looks like any beside it.
        for triangle in &fine.mesh.triangles {
            let known = triangle.iter().find_map(|&point| points[point as usize]);
            triangle.iter().for_each(|&point| points[point as usize] = points[point as usize].or(known));
        }
        let mut points: Vec<u8> = points.into_iter().map(Option::unwrap_or_default).collect();

        let is_used: Vec<bool> = spread.shares.iter().map(|share| *share > 0.0).collect();
        let (filaments, now) = filaments.only(&is_used);
        for filament in triangles.iter_mut().chain(&mut points) {
            *filament = now[usize::from(*filament)] as u8;
        }
        let mut shares = vec![0.0; filaments.colours.len()];
        spread.shares.iter().zip(now).for_each(|(share, now)| shares[now] += share);
        spread.shares = shares;
        if !filaments.unused().is_empty() {
            // Base and name can have another one now.
            spread.changes = layer(method).map(|layer| layers::changes(&mesh, &triangles, layer));
        }
        Self { triangles, shown: shown(&filaments), filaments, spread, split: Some(Split { mesh, points }) }
    }

    /// The surface to which the triangles belong: that of a finished figure, or the same shape cut along the borders between
    /// filaments.
    pub fn mesh<'a>(&'a self, finished: &'a Mesh) -> &'a Mesh {
        self.split.as_ref().map_or(finished, |split| &split.mesh)
    }

    /// The filament of each point of the fine surface, if the figure itself has several.
    pub fn points(&self) -> Option<&[u8]> {
        self.split.as_ref().map(|split| &split.points[..])
    }

    /// For pictures of [`Self::mesh`].
    pub fn paint(&self) -> Paint<'_> {
        Paint::Triangles { colors: &self.shown, triangles: &self.triangles }
    }
}

/// The points of a round dot, and how much each of them has of it: less over its edge, which is so many mm wide.
pub(crate) fn dot(
    net: &Net,
    places: &[Vec3],
    middle: usize,
    radius: f32,
    edge: f32,
) -> impl Iterator<Item = (usize, f32)> {
    let points = net.within(places, middle, radius + edge).into_iter();
    points.map(move |(point, far)| (point, ((radius - far) / edge + 0.5).clamp(0.0, 1.0)))
}

fn shown(filaments: &Filaments) -> Vec<[u8; 3]> {
    filaments.shown().into_iter().map(|Colour(colour)| colour).collect()
}

/// The filament of each point of a fine surface, before anything is tidied.
struct Given {
    filaments: Vec<u8>,
    /// How much each filament counts there.
    shares: Vec<Shares>,
    /// Somebody has set it, so it stays however small it is.
    is_by_hand: Vec<bool>,
}

impl Given {
    fn new(marked: &Marked, filaments: &Filaments, places: &[Spotted]) -> Self {
        let Marked { fine, markings, net, size, areas: sizes, .. } = marked;
        let of_figure: Vec<Colour> = filaments.of_figure().iter().copied().flatten().collect();
        let mut given = markings.give(&of_figure).1;
        let mut by_hand = vec![false; given.len()];
        let mut dots = Vec::new();
        for (place, &filament) in places.iter().zip(filaments.of_places()) {
            let Some(point) = fine.nearest(place.at) else { continue };
            match place.size_mm {
                Some(size) => dots.push((point, size / 2.0, filament)),
                None => {
                    let marking = marked.of(point).unwrap_or(0);
                    given[marking] = filament as u8;
                    by_hand[marking] = f64::from(sizes[marking]) < areas::LEAST;
                }
            }
        }
        let of_marking = |(point, &piece): (usize, &Piece)| {
            marked.of(point).map_or(filaments.of(piece) as u8, |marking| given[marking])
        };
        let mut all: Vec<u8> = fine.pieces.par_iter().enumerate().map(of_marking).collect();
        let is_by_hand = |point| marked.of(point).is_some_and(|marking| by_hand[marking]);
        let mut is_by_hand: Vec<bool> = (0..all.len()).map(is_by_hand).collect();
        let mut shares: Vec<Shares> = net.spread(&shades::shares(&all), SMOOTH * size);
        // The markings were found on a coarser surface, so their borders are ragged here.
        for (point, share) in
            shares.iter().enumerate().filter(|(point, _)| !is_by_hand[*point] && net.has(*point))
        {
            let own = usize::from(all[point]);
            let most = (0..share.len()).fold(own, |most, it| if share[it] > share[most] { it } else { most });
            all[point] = most as u8;
        }
        for (middle, radius, filament) in dots {
            for (point, share) in dot(net, &fine.mesh.positions, middle, radius, EDGE) {
                shares[point].iter_mut().for_each(|other| *other *= 1.0 - share);
                shares[point][filament] += share;
                if share > 0.5 || point == middle {
                    all[point] = filament as u8;
                    is_by_hand[point] = true;
                }
            }
        }
        Self { filaments: all, shares, is_by_hand }
    }
}

impl Spread {
    /// Tidies the filaments of all triangles, and measures what is left.
    fn tidied(
        mesh: &Mesh,
        pieces: &[Piece],
        is_by_hand: impl Fn(usize) -> bool,
        triangles: &mut [u8],
        count: usize,
        method: Method,
    ) -> Self {
        let sizes = areas::sizes(mesh);
        areas::tidy(mesh, pieces, &sizes, &is_by_hand, triangles);
        let (mut shares, mut has_dots) = (vec![0.0; count], vec![false; count]);
        for i in (0..triangles.len()).filter(|&i| pieces[i] == Piece::Figure) {
            let filament = usize::from(triangles[i]);
            shares[filament] += sizes[i];
            has_dots[filament] |= is_by_hand(i);
        }
        // What is so small belongs to the base or the name, whose edges reach up the feet.
        let is_beside = |(share, has_dots): &(&mut f64, bool)| **share < areas::LEAST && !has_dots;
        shares.iter_mut().zip(has_dots).filter(is_beside).for_each(|(share, _)| *share = 0.0);
        let all = shares.iter().sum::<f64>().max(f64::MIN_POSITIVE);
        let shares = shares.into_iter().map(|share| (share / all) as f32).collect();
        let changes = layer(method).map(|layer| layers::changes(mesh, triangles, layer));
        Self { shares, changes }
    }

    /// Everything in a single filament.
    pub fn single(method: Method) -> Self {
        Self { shares: vec![1.0], changes: layer(method).map(|_| 0) }
    }

    /// What the changes cost. `None` if there are none.
    ///
    /// Measured with Bambu Studio for an X1 Carbon, on 8 subjects: 1.7 minutes and 0.35 g for each change. That goes for the
    /// colours that the app chooses for animals. The more different two colours are, the more it takes.
    pub fn cost(&self) -> Option<Cost> {
        let changes = self.changes.filter(|changes| *changes > 0)? as f32;
        let to = |step: f32, value: f32| (value / step).round() * step;
        let minutes = 1.7 * changes + 2.0;
        let (minutes, grams) = match to(5.0, minutes) {
            short if short < 60.0 => (short, None),
            _ => (to(60.0, minutes), Some(to(10.0, 0.35 * changes) as u32)),
        };
        let changes = if changes < 100.0 { changes } else { to(10.0, changes) };
        Some(Cost { changes: changes as u32, minutes: minutes as u32, grams })
    }
}

/// The usual height of a layer in mm. A print service with powder has no filament to change.
fn layer(method: Method) -> Option<f32> {
    match method {
        Method::Filament04 => Some(0.2),
        Method::Filament02 => Some(0.1),
        Method::PrintService => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use miniaturist_figure::Spot;

    use super::*;
    use crate::{
        ColourName, Colours, Fine, Markings, Place, Source,
        shapes::{Figured, figured_as, on_base},
    };

    #[test]
    fn base_and_name_get_their_own_filament() {
        let painted = on_base("Mo", |_, _| 0);
        let colours = Colours {
            base: Some(ColourName::White.colour()),
            name: Some(ColourName::Black.colour()),
            ..Colours::default()
        };
        let filaments = colours.filaments(&[], true, true);
        let print = Print::new(&painted.mesh, &painted.pieces, &filaments, Method::Filament04);
        let expected: Vec<_> = painted.pieces.iter().map(|&piece| piece as u8).collect();
        // Where feet and base meet there can be slivers that belong to neither.
        let moved = print.triangles.iter().zip(&expected).filter(|(told, expected)| told != expected).count();
        assert!(moved * 100 < expected.len(), "{moved} of {}", expected.len());
        let Spread { shares, changes } = &print.spread;
        // What is only on base or name is no share of the figure.
        assert_eq!(shares, &[1.0, 0.0, 0.0]);
        // The layers of the letters have a filament more than the others.
        assert!((3..=8).contains(&changes.unwrap()), "{changes:?}");
        let powder = Print::new(&painted.mesh, &painted.pieces, &filaments, Method::PrintService);
        assert_eq!(powder.spread.changes, None);
        assert_eq!(powder.triangles, print.triangles);
    }

    /// A brown animal with cream behind and grey feet, and its markings. The grey ends just above the base.
    fn animal() -> (Figured, Marked) {
        let figured = figured_as(
            |at| match at {
                at if at.z < 0.6 => [70, 70, 72],
                at if at.x < -12.0 => [226, 214, 186],
                _ => ColourName::Brown.colour().0,
            },
            |recipe| recipe.base.name = "oe".into(),
        );
        let Figured { raw, figure } = &figured;
        let markings = Arc::new(Markings::new(raw, &raw.colors, &figure.stand));
        let fine = Fine::new(&figure.finished, &figure.pieces, figure.stand.height_mm);
        let marked = Marked::new(Arc::new(fine), markings, &figure.stand);
        (figured, marked)
    }

    /// Size and filament of every area that is not wholly on the base or in the name.
    fn areas_on_figure(print: &Print, base_top: f32) -> Vec<(f64, u8)> {
        let mesh = print.mesh(&Mesh::default()).clone();
        let mut sides = std::collections::BTreeMap::<[u32; 2], Vec<u32>>::new();
        for (i, &[a, b, c]) in (0..).zip(&mesh.triangles) {
            for [a, b] in [[a, b], [b, c], [c, a]] {
                sides.entry([a.min(b), a.max(b)]).or_default().push(i);
            }
        }
        assert!(sides.values().all(|both| both.len() == 2), "closed without any point being joined");
        let filament = |triangle: u32| print.triangles[triangle as usize];
        let same = sides.values().filter(|both| filament(both[0]) == filament(both[1]));
        let numbers =
            miniaturist_geometry::connected(mesh.triangles.len(), same.map(|both| [both[0], both[1]]));
        let mut all = std::collections::BTreeMap::<u32, (f64, u8, f32)>::new();
        for ((&number, size), i) in numbers.iter().zip(areas::sizes(&mesh)).zip(0..) {
            let top = mesh.corners(mesh.triangles[i as usize]).iter().fold(0.0, |top, at| at.z.max(top));
            let area = all.entry(number).or_insert((0.0, filament(i), 0.0));
            *area = (area.0 + size, area.1, area.2.max(top));
        }
        all.values().filter(|area| area.2 > base_top + 1.5).map(|area| (area.0, area.1)).collect()
    }

    #[test]
    fn a_figure_in_several_filaments_is_whole_and_tidy() {
        let (Figured { figure, .. }, marked) = animal();
        let colours = Colours {
            figure: Source::Model,
            filaments: Some(
                [ColourName::Brown, ColourName::Ivory, ColourName::Black].map(ColourName::colour).to_vec(),
            ),
            base: Some(ColourName::White.colour()),
            ..Colours::default()
        };
        let filaments = colours.filaments(&[], true, true);
        let print = Print::split(&marked, &filaments, &[], Method::Filament04);
        let mesh = print.mesh(&figure.finished);
        assert_eq!(print.triangles.len(), mesh.triangles.len());
        assert!(mesh.surface().is_closed() && mesh.body_labels().1 == 1);
        assert!((mesh.volume() / figure.finished.volume() - 1.0).abs() < 1e-6);
        assert!((mesh.area() / figure.finished.area() - 1.0).abs() < 1e-5);
        let areas = areas_on_figure(&print, figure.base_top);
        assert!(areas.iter().all(|(size, _)| *size >= 6.0), "{areas:?}");
        let used = |filament| areas.iter().any(|area| area.1 == filament);
        assert!(used(0) && used(1), "{areas:?}");
        // The name is the darkest one, the base is as chosen, and nothing of the base is below the letters.
        assert_eq!([Piece::Base, Piece::Name].map(|piece| filaments.of(piece)), [3, 2]);
        assert!(print.spread.shares.iter().sum::<f32>() > 0.999 && print.spread.changes.unwrap() > 20);

        // The points say the same as the triangles.
        let points = print.points().unwrap();
        let fine = &marked.fine;
        assert_eq!(points.len(), fine.pieces.len());
        for x in [-0.4, 0.4] {
            let spot = Spot { x, y: 0.0, z: 1.0 };
            let point = marked.fine.nearest(figure.stand.place(spot)).unwrap();
            assert_eq!(points[point] == 1, figure.stand.place_in_model(spot).x < -12.0, "{spot:?}");
        }
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let again = pool.install(|| Print::split(&marked, &filaments, &[], Method::Filament04));
        assert!(again.triangles == print.triangles && again.mesh(mesh).positions == mesh.positions);
    }

    #[test]
    fn a_filament_that_nothing_is_like_is_not_used() {
        let (_, marked) = animal();
        let mut colours = Colours {
            figure: Source::Model,
            filaments: Some(
                [ColourName::Purple, ColourName::Brown, ColourName::Ivory].map(ColourName::colour).to_vec(),
            ),
            ..Colours::default()
        };
        let print = |colours: &Colours| {
            Print::split(&marked, &colours.filaments(&[], true, true), &[], Method::Filament04)
        };
        // As the darkest one, the purple would be that of the name.
        let all = print(&colours);
        assert_eq!(all.filaments.unused(), [ColourName::Purple.colour()]);
        let few = (&all.filaments.colours, &all.shown, &all.spread.shares);
        assert_eq!((few.0.len(), few.1.len(), few.2.len()), (2, 2, 2));
        // It is the same as if nobody had chosen it.
        colours.filaments = colours.filaments.map(|all| all[1..].to_vec());
        let without = print(&colours);
        assert!(without.filaments.unused().is_empty() && without.shown == all.shown);
        assert!(without.triangles == all.triangles && without.points() == all.points());
        assert_eq!(without.spread, all.spread);
    }

    #[test]
    fn a_dot_stays_however_small() {
        let (Figured { figure, .. }, marked) = animal();
        // On the brown side, whichever way the animal looks.
        let is_brown = |spot: &Spot| figure.stand.place_in_model(*spot).x > 0.0;
        let spot = [-0.3, 0.3].map(|x| Spot { x, y: 0.0, z: 1.0 }).into_iter().find(is_brown).unwrap();
        let at = figure.stand.place(spot);
        let place = Place { at: figure.stand.spot(at), size: Some(0.0), colour: ColourName::Black.colour() };
        let mut colours = Colours {
            figure: Source::Model,
            filaments: Some([ColourName::Brown, ColourName::Ivory].map(ColourName::colour).to_vec()),
            places: vec![place],
            ..Colours::default()
        };
        let print = |colours: &Colours, size_mm| {
            let filaments = colours.filaments(&[], true, true);
            Print::split(&marked, &filaments, &[Spotted { at, size_mm }], Method::Filament04)
        };
        for size in [1.0f64, 1.5, 6.0] {
            let areas = areas_on_figure(&print(&colours, Some(size as f32)), figure.base_top);
            let dots: Vec<f64> = areas.iter().filter(|area| area.1 == 2).map(|area| area.0).collect();
            let round = std::f64::consts::PI * size * size / 4.0;
            assert!(
                dots.len() == 1 && (dots[0] / round - 1.0).abs() < 0.15,
                "{size} mm: {dots:?}, not {round}"
            );
        }
        // The whole marking, up to its borders. Nothing brown is left then.
        let whole = print(&colours, None);
        assert_eq!(whole.filaments.unused(), [ColourName::Brown.colour()]);
        assert_eq!(whole.filaments.of_places(), [1]);
        assert!(whole.spread.shares[1] > 0.5, "{:?}", whole.spread);
        // One in a colour of the figure needs no other filament.
        colours.places[0].colour = ColourName::Ivory.colour();
        assert_eq!(print(&colours, Some(1.5)).spread.shares.len(), 2);
    }

    /// Somebody who taps a colour looks at the figure. It has more triangles than the shaggiest dog so far.
    #[test]
    #[ignore = "measures time, so nothing else should run beside it"]
    fn a_tap_takes_at_most_half_a_second() {
        let (Figured { raw, figure }, _) = animal();
        let (mut mesh, mut pieces) = (figure.finished.clone(), figure.pieces.clone());
        crate::fine::refine(&mut mesh, &mut pieces, |_| true, 0.4);
        assert!(mesh.triangles.len() > 1_400_000, "{}", mesh.triangles.len());
        let fine = Arc::new(Fine::new(&mesh, &pieces, figure.stand.height_mm));
        let marked =
            Marked::new(fine, Arc::new(Markings::new(&raw, &raw.colors, &figure.stand)), &figure.stand);
        let filaments = [ColourName::Brown, ColourName::Ivory, ColourName::Black].map(ColourName::colour);
        let colours =
            Colours { figure: Source::Model, filaments: Some(filaments.into()), ..Colours::default() };
        let start = std::time::Instant::now();
        Print::split(&marked, &colours.filaments(&[], true, true), &[], Method::Filament04);
        let time = start.elapsed();
        println!("{} triangles: {time:?}", mesh.triangles.len());
        assert!(time.as_secs_f32() < 0.5, "{time:?}");
    }

    #[test]
    fn the_cost_is_a_round_number() {
        let cost = |changes| Spread { shares: vec![], changes: Some(changes) }.cost();
        let told = |changes, minutes, grams| Some(Cost { changes, minutes, grams });
        assert_eq!(cost(0), None);
        assert_eq!(cost(4), told(4, 10, None));
        assert_eq!(cost(6), told(6, 10, None));
        assert_eq!(cost(33), told(33, 60, Some(10)));
        assert_eq!(cost(447), told(450, 13 * 60, Some(160)));
        assert_eq!(Spread::single(Method::Filament04).cost(), None);
        assert_eq!(Spread::single(Method::PrintService).cost(), None);
    }
}
