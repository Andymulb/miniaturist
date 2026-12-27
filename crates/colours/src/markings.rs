//! The markings of an animal: areas that differ from what lies directly beside them. A colour that changes slowly, as from
//! light into shadow, makes no border. They don't depend on any filament.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
    sync::Arc,
};

use kiddo::{ImmutableKdTree, SquaredEuclidean};
use miniaturist_figure::{Piece, Stand};
use miniaturist_geometry::{Mesh, glam::Vec3};
use rayon::prelude::*;

use crate::{
    Colour, Fine,
    cloud::lights,
    difference::{difference, lab_of},
    even::even,
    fine::{refine, scale},
    net::Net,
    shades,
    tone::Tone,
};

/// All lengths here belong to a figure of this height in mm. A larger one shows the same markings, only larger.
const USUAL: f32 = 70.0;
/// Edges of the cells in which markings are looked for, in mm.
const CELL: f32 = 0.35;
/// Colours finer than so many mm are noise.
const NOISE: f32 = 0.35;
/// Two markings side by side are so different at their border, in CIEDE2000.
const CLEAR: f32 = 8.0;
/// The same for one smaller than [`SMALL`].
const CLEAR_IF_SMALL: f32 = 14.0;
/// Where the border alone doesn't decide, the difference of the whole areas counts, too.
const WHOLE: f32 = 14.0;
/// In mm².
const SMALL: f32 = 4.0;
/// Smaller ones are no marking.
const LEAST: f32 = 1.0;
/// So many mm on both sides of a border tell how clear it is.
const RIM: f32 = 1.0;
/// Belongs to no marking, because it is on the base or the name.
const NONE: u32 = u32::MAX;

/// The markings of a raw model. A figure gets them with [`Marked`], and keeps them at any height and after every repair: the
/// smallest change of the surface can tip the balance between one marking and two.
#[derive(Debug)]
pub struct Markings {
    /// From the raw model to its size as a usual figure, in mm.
    size: f32,
    /// Places on the surface of the raw model, in that size. None without points.
    places: Option<ImmutableKdTree<f32, 3>>,
    /// The number of the marking of each place.
    numbers: Vec<u32>,
    /// The largest one first.
    pub(crate) found: Vec<Marking>,
    /// Those that touch.
    pub(crate) pairs: Vec<[u32; 2]>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Marking {
    /// In CIELAB.
    pub colour: Vec3,
    /// In mm².
    pub area: f32,
}

impl Markings {
    /// `colors` holds one colour for each point of the raw model. Of the figure that was made from it, only how large the model
    /// was then matters.
    pub fn new(raw: &Mesh, colors: &[[u8; 3]], stand: &Stand) -> Self {
        let size = Self::size(stand);
        let (mesh, lights) = coarse(raw, colors, size);
        let net = Net::new(&mesh, |_| true);
        let calm = net.spread(&lights, NOISE);
        let calm: Vec<_> = calm.into_par_iter().map(|light| lab_of(Vec3::from(light)).to_array()).collect();
        let even = even(&mesh, &net, &calm);
        let shades = shades::split(&net, &even);
        let (numbers, found) = join(&mesh, &net, &even, &shades);
        let beside = |i: usize| {
            let numbers = &numbers;
            let pairs = net.around(i).iter().map(move |&(other, _)| [numbers[i], numbers[other as usize]]);
            pairs.filter(|[one, other]| one < other && *other != NONE)
        };
        let mut pairs: Vec<_> = (0..numbers.len()).into_par_iter().flat_map_iter(beside).collect();
        pairs.par_sort_unstable();
        pairs.dedup();
        // Points without a surface belong to nothing.
        let on_surface = numbers.iter().zip(&mesh.positions).filter(|(number, _)| **number != NONE);
        let (numbers, places): (Vec<u32>, Vec<[f32; 3]>) =
            on_surface.map(|(number, place)| (*number, place.to_array())).unzip();
        let places = ImmutableKdTree::new_from_slice(&places).ok().filter(|_| !numbers.is_empty());
        Self { size, places, numbers, found, pairs }
    }

    /// The same markings in the tone of the photo. They look for their filaments with it, but which ones there are and where
    /// they end is told by the model's own colours: in brighter ones, the light on a back becomes a marking.
    pub fn in_tone(mut self, tone: &Tone) -> Self {
        self.found.iter_mut().for_each(|marking| marking.colour = tone.on_marking(marking.colour));
        self
    }

    /// How large the raw model is as a figure of the usual height. Only that decides which markings are found, so figures for
    /// which it is the same share them. It is another one if the raw model lies on another side.
    pub fn size(stand: &Stand) -> f32 {
        stand.from_model.matrix3.x_axis.length() * USUAL
    }

    /// The marking at a place in mm on a finished figure.
    fn at(&self, place: Vec3, stand: &Stand) -> u32 {
        let in_model = stand.from_model.inverse().transform_point3(stand.on_subject(place) / stand.height_mm);
        let nearest = |tree: &ImmutableKdTree<f32, 3>| {
            tree.query(&(in_model * self.size).to_array())
                .nearest_one::<SquaredEuclidean<f32>>()
                .execute()
                .item
        };
        self.places.as_ref().map_or(NONE, |places| self.numbers[nearest(places) as usize])
    }
}

/// The surface of a raw model with one point in each cell of a grid, in mm, and amounts of light there. That is fine enough for
/// markings, and raw models can have millions of points.
fn coarse(raw: &Mesh, colors: &[[u8; 3]], size: f32) -> (Mesh, Vec<[f32; 3]>) {
    let mut mesh = Mesh::new(raw.positions.par_iter().map(|&at| at * size).collect(), raw.triangles.clone());
    let mut lights = lights(colors);
    lights.resize(mesh.positions.len(), Vec3::ONE);
    let mut labels = vec![(); mesh.triangles.len()];
    for [a, b] in refine(&mut mesh, &mut labels, |()| true, CELL) {
        lights.push(lights[a as usize].midpoint(lights[b as usize]));
    }
    let cell = |(at, i): (&Vec3, u32)| ((*at / CELL).floor().as_ivec3().to_array(), i);
    let count = mesh.positions.len() as u32;
    let mut cells: Vec<_> = mesh.positions.par_iter().zip(0..count).map(cell).collect();
    cells.par_sort_unstable();
    let mut numbers = vec![0; cells.len()];
    let (mut positions, mut mixed) = (Vec::new(), Vec::new());
    for points in cells.chunk_by(|a, b| a.0 == b.0) {
        let points = || points.iter().map(|(_, point)| *point as usize);
        points().for_each(|point| numbers[point] = positions.len() as u32);
        let share = 1.0 / points().count() as f32;
        positions.push(points().map(|point| mesh.positions[point]).sum::<Vec3>() * share);
        mixed.push((points().map(|point| lights[point]).sum::<Vec3>() * share).to_array());
    }
    let triangle = |triangle: &[u32; 3]| {
        let [a, b, c] = triangle.map(|point| numbers[point as usize]);
        // Begun with its first point, so that the same triangle always looks the same.
        [[a, b, c], [b, c, a], [c, a, b]].into_iter().min().filter(|_| a != b && b != c && c != a)
    };
    let mut triangles: Vec<_> = mesh.triangles.par_iter().filter_map(triangle).collect();
    triangles.par_sort_unstable();
    triangles.dedup();
    (Mesh::new(positions, triangles), mixed)
}

/// A finished figure with its markings.
#[derive(Debug)]
pub struct Marked {
    pub(crate) fine: Arc<Fine>,
    pub(crate) markings: Arc<Markings>,
    /// By how much all lengths of the figure are larger than usual.
    pub(crate) size: f32,
    /// The surface of the figure itself, without base and name.
    pub(crate) net: Net,
    /// The number of the marking of each point. Base and name have none.
    numbers: Vec<u32>,
    /// How much of the figure each marking covers, in mm².
    pub(crate) areas: Vec<f32>,
}

impl Marked {
    /// Brings the markings of a raw model over to the figure that was made from it.
    pub fn new(fine: Arc<Fine>, markings: Arc<Markings>, stand: &Stand) -> Self {
        let at = |(&place, &piece): (&Vec3, &Piece)| match piece {
            Piece::Figure => markings.at(place, stand),
            _ => NONE,
        };
        let numbers: Vec<u32> = fine.mesh.positions.par_iter().zip(&fine.pieces).map(at).collect();
        let net = fine.net();
        let mut areas = vec![0.0; markings.found.len()];
        for (i, &number) in numbers.iter().enumerate().filter(|(_, number)| **number != NONE) {
            areas[number as usize] += net.area(i);
        }
        Self { fine, markings, size: scale(stand.height_mm), net, numbers, areas }
    }

    /// The filaments that suit the figure best, see [`Markings::suggest`].
    pub fn suggest(&self, owned: &[Colour], others: &[Colour]) -> Vec<Colour> {
        self.markings.suggest(owned, others)
    }

    /// The number of the marking of a point, or none on base and name.
    pub fn of(&self, point: usize) -> Option<usize> {
        (self.numbers[point] != NONE).then_some(self.numbers[point] as usize)
    }

    /// How much of the figure a marking covers, from 0 to 1.
    pub fn share(&self, marking: usize) -> f32 {
        self.areas[marking] / self.areas.iter().sum::<f32>()
    }

    /// How many markings there are.
    pub fn count(&self) -> usize {
        self.areas.len()
    }

    /// The surface with small triangles, to whose points all numbers belong.
    pub fn fine(&self) -> &Fine {
        &self.fine
    }
}

/// An area of one shade, on the way to a marking.
struct Area {
    /// Its colours in CIELAB, each times its size.
    sum: Vec3,
    size: f32,
    /// What lies along the borders to other areas.
    rims: BTreeMap<u32, Rim>,
    /// The area that it was joined to.
    part_of: Option<u32>,
}

/// What lies on both sides close to a border, added up.
#[derive(Clone, Copy, Default)]
struct Rim {
    own: Vec3,
    other: Vec3,
    count: f32,
}

impl Rim {
    fn add(&mut self, more: Self) {
        self.own += more.own;
        self.other += more.other;
        self.count += more.count;
    }

    fn turned(self) -> Self {
        Self { own: self.other, other: self.own, ..self }
    }
}

/// How clearly two areas are different. Below 1, they are one marking.
fn clear(areas: &[Area], [a, b]: [u32; 2]) -> f32 {
    let [one, other] = [a, b].map(|area| &areas[area as usize]);
    let rim = one.rims[&b];
    let contrast = difference(rim.own / rim.count, rim.other / rim.count);
    match one.size.min(other.size) {
        smaller if smaller < LEAST => 0.0,
        smaller if smaller < SMALL => contrast / CLEAR_IF_SMALL,
        _ => (contrast / CLEAR).hypot(difference(one.sum / one.size, other.sum / other.size) / WHOLE),
    }
}

/// Joins areas of one shade until every border is clear, the least clear one first. Returns the number of the marking of each
/// point.
fn join(mesh: &Mesh, net: &Net, colours: &[[f32; 3]], shades: &[u8]) -> (Vec<u32>, Vec<Marking>) {
    let (numbers, mut areas) = areas(mesh, net, colours, shades);
    // In millionths, so that they can be put in order.
    let clear = |areas: &[Area], pair| (clear(areas, pair) * 1e6) as u64;
    let is_one = |clear: u64| clear < 1_000_000;
    let mut waiting = BinaryHeap::new();
    for a in 0..areas.len() as u32 {
        for &b in areas[a as usize].rims.keys().filter(|b| a < **b) {
            waiting.push(Reverse((clear(&areas, [a, b]), [a, b])));
        }
    }
    while let Some(Reverse((before, pair))) = waiting.pop() {
        let [a, b] = pair;
        let is_there = areas[a as usize].part_of.is_none() && areas[a as usize].rims.contains_key(&b);
        if !is_one(before) || !is_there {
            continue;
        }
        let now = clear(&areas, pair);
        if now != before {
            // One of them has grown since. It waits again with its new value.
            waiting.push(Reverse((now, pair)));
            continue;
        }
        let (stays, goes) = if areas[a as usize].size >= areas[b as usize].size { (a, b) } else { (b, a) };
        absorb(&mut areas, stays, goes);
        for &other in areas[stays as usize].rims.keys() {
            let pair = [stays.min(other), stays.max(other)];
            waiting.push(Reverse((clear(&areas, pair), pair)));
        }
    }

    let mut left: Vec<u32> =
        (0..areas.len() as u32).filter(|&i| areas[i as usize].part_of.is_none()).collect();
    left.sort_by(|&a, &b| areas[b as usize].size.total_cmp(&areas[a as usize].size).then(a.cmp(&b)));
    let mut places = vec![NONE; areas.len()];
    left.iter().zip(0..).for_each(|(&area, place)| places[area as usize] = place);
    let place = |mut area: u32| {
        while let Some(next) = areas[area as usize].part_of {
            area = next;
        }
        places[area as usize]
    };
    let of: Vec<u32> = (0..areas.len() as u32).map(place).collect();
    let numbers = numbers.into_iter().map(|number| of.get(number as usize).copied().unwrap_or(NONE));
    let marking = |&area: &u32| {
        let Area { sum, size, .. } = areas[area as usize];
        Marking { colour: sum / size, area: size }
    };
    (numbers.collect(), left.iter().map(marking).collect())
}

fn absorb(areas: &mut [Area], stays: u32, goes: u32) {
    let gone = &mut areas[goes as usize];
    gone.part_of = Some(stays);
    let (sum, size, rims) = (gone.sum, gone.size, std::mem::take(&mut gone.rims));
    let area = &mut areas[stays as usize];
    area.sum += sum;
    area.size += size;
    area.rims.remove(&goes);
    for (other, rim) in rims.into_iter().filter(|(other, _)| *other != stays) {
        areas[stays as usize].rims.entry(other).or_default().add(rim);
        let of_other = &mut areas[other as usize].rims;
        of_other.remove(&goes);
        of_other.entry(stays).or_default().add(rim.turned());
    }
}

/// The areas of one shade each, and the number of the one that each point belongs to.
fn areas(mesh: &Mesh, net: &Net, colours: &[[f32; 3]], shades: &[u8]) -> (Vec<u32>, Vec<Area>) {
    let mut numbers = vec![NONE; shades.len()];
    let mut areas = Vec::<Area>::new();
    let mut waiting = Vec::new();
    for first in (0..shades.len()).filter(|&i| net.has(i)) {
        if numbers[first] != NONE {
            continue;
        }
        let number = areas.len() as u32;
        let mut area = Area { sum: Vec3::ZERO, size: 0.0, rims: BTreeMap::new(), part_of: None };
        numbers[first] = number;
        waiting.push(first);
        while let Some(i) = waiting.pop() {
            area.sum += Vec3::from(colours[i]) * net.area(i);
            area.size += net.area(i);
            for &(other, _) in net.around(i) {
                let other = other as usize;
                if numbers[other] == NONE && shades[other] == shades[i] {
                    numbers[other] = number;
                    waiting.push(other);
                }
            }
        }
        areas.push(area);
    }

    let is_at_border =
        |&i: &usize| net.around(i).iter().any(|&(other, _)| numbers[other as usize] != numbers[i]);
    let points: Vec<usize> = (0..shades.len()).into_par_iter().filter(is_at_border).collect();
    let sides: Vec<Vec3> = points.par_iter().map(|&i| side(mesh, net, colours, &numbers, i, RIM)).collect();
    let side = |point: usize| points.binary_search(&point).map_or(Vec3::ZERO, |at| sides[at]);
    for &i in &points {
        for &(other, _) in net.around(i) {
            let (own, neighbour) = (numbers[i], numbers[other as usize]);
            if own != neighbour {
                let rim = Rim { own: side(i), other: side(other as usize), count: 1.0 };
                areas[own as usize].rims.entry(neighbour).or_default().add(rim);
            }
        }
    }
    (numbers, areas)
}

/// The colour of an area close to a point of its border, but not right at it, where both colours mix.
fn side(mesh: &Mesh, net: &Net, colours: &[[f32; 3]], numbers: &[u32], point: usize, reach: f32) -> Vec3 {
    let far = |i: usize| mesh.positions[i].distance(mesh.positions[point]);
    let mut seen = vec![point];
    let mut next = 0;
    // First what is closer than half the reach, then the rest.
    let mut sums = [(Vec3::ZERO, 0.0); 2];
    while let Some(&i) = seen.get(next) {
        next += 1;
        let sum = &mut sums[usize::from(far(i) > 0.5 * reach)];
        sum.0 += Vec3::from(colours[i]) * net.area(i);
        sum.1 += net.area(i);
        for &(other, _) in net.around(i) {
            let other = other as usize;
            if numbers[other] == numbers[point] && far(other) <= reach && !seen.contains(&other) {
                seen.push(other);
            }
        }
    }
    let [near, away] = sums;
    let (sum, area) = if away.1 > 0.0 { away } else { near };
    sum / area
}

#[cfg(test)]
mod tests {
    use miniaturist_figure::{Recipe, Repair, Spot};

    use super::*;
    use crate::{
        Colour, ColourName,
        shapes::{Figured, figured, figured_as},
    };

    const BROWN: [u8; 3] = ColourName::Brown.colour().0;
    const CREAM: [u8; 3] = [226, 214, 186];

    fn found(figured: &Figured) -> Arc<Markings> {
        let Figured { raw, figure } = figured;
        Arc::new(Markings::new(raw, &raw.colors, &figure.stand))
    }

    fn marked(Figured { figure, .. }: &Figured, markings: &Arc<Markings>) -> Marked {
        assert_eq!(Markings::size(&figure.stand), markings.size);
        let fine = Fine::new(&figure.finished, &figure.pieces, figure.stand.height_mm);
        Marked::new(Arc::new(fine), markings.clone(), &figure.stand)
    }

    #[test]
    fn two_clear_markings_stay_two() {
        let animal = figured(|at| if at.x < 0.0 { BROWN } else { CREAM });
        let markings = found(&animal);
        // Along the border, the colours of the points mix. That can leave narrow seams.
        let sizes: Vec<f32> = markings.found.iter().map(|marking| marking.area).collect();
        let rest: f32 = sizes[2..].iter().sum();
        assert!(rest < 0.02 * sizes[1], "{sizes:?}");
        let marked = marked(&animal, &markings);
        for spot in [-0.3, -0.1, 0.1, 0.3].map(|x| Spot { x, y: 0.0, z: 1.0 }) {
            let point = marked.fine.nearest(animal.figure.stand.place(spot)).unwrap();
            let marking = marked.of(point).unwrap();
            let is_light = markings.found[marking].colour.x > 60.0;
            assert_eq!(is_light, animal.figure.stand.place_in_model(spot).x > 0.0, "{spot:?}");
            assert!((0.4..0.6).contains(&marked.share(marking)), "{}", marked.share(marking));
        }
        // Base and name have none.
        for (point, &piece) in marked.fine.pieces.iter().enumerate() {
            assert_eq!(marked.of(point).is_some(), piece == Piece::Figure);
        }
    }

    #[test]
    fn a_shadow_makes_no_marking() {
        let animal = figured(|at| BROWN.map(|part| (f32::from(part) * (0.25 + 0.75 * at.z / 60.0)) as u8));
        assert_eq!(found(&animal).found.len(), 1);
    }

    #[test]
    fn markings_stay_at_any_height_and_after_a_repair() {
        // Close enough to be joined or not, however the surface changes.
        let coat = |at: Vec3| match at.x {
            x if x < -12.0 => [120, 84, 60],
            x if x < 11.0 => [138, 98, 70],
            _ => [100, 70, 50],
        };
        let animal = figured(coat);
        let markings = found(&animal);
        let first = marked(&animal, &markings);
        let spots: Vec<Spot> = (0..first.fine.pieces.len())
            .step_by(first.fine.pieces.len() / 400)
            .filter(|&point| first.of(point).is_some())
            .map(|point| animal.figure.stand.spot(first.fine.mesh.positions[point]))
            .collect();
        let at = |figured: &Figured, spots: &[Spot]| -> Vec<Option<usize>> {
            let marked = marked(figured, &markings);
            let of = |&spot: &Spot| marked.of(marked.fine.nearest(figured.figure.stand.place(spot)).unwrap());
            spots.iter().map(of).collect()
        };
        let before = at(&animal, &spots);
        assert!(spots.len() > 200, "{}", spots.len());
        let thicker = Repair::Thicken { at: spots[7], radius: 0.1, by_mm: 1.0, below_mm: None };
        let changes: [&dyn Fn(&mut Recipe); 3] =
            [&|recipe| recipe.height_mm = 70.0, &|recipe| recipe.height_mm = 100.0, &|recipe| {
                recipe.repairs.push(thicker)
            }];
        for change in changes {
            let after = at(&figured_as(coat, change), &spots);
            let moved = before.iter().zip(&after).filter(|(before, after)| before != after).count();
            assert!(moved * 50 < spots.len(), "{moved} of {}", spots.len());
        }
    }

    #[test]
    fn threads_make_no_difference() {
        let animal = figured(|at| if at.x + at.z < 20.0 { BROWN } else { CREAM });
        let told = |markings: &Markings| format!("{:?} {:?}", markings.numbers, markings.found);
        let many = found(&animal);
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        assert_eq!(told(&many), told(&pool.install(|| found(&animal))));
    }

    #[test]
    fn suggests_few_filaments_that_a_print_can_have() {
        // Three colours, and a fourth on very little.
        let animal = figured(|at| match (at.x, at.z) {
            (x, z) if x > 33.0 && z > 56.0 => [200, 40, 40],
            (x, _) if x < -12.0 => BROWN,
            (x, _) if x < 5.0 => [70, 70, 72],
            _ => CREAM,
        });
        let markings = found(&animal);
        let all = ColourName::ALL.map(ColourName::colour);
        let names = |owned: &[Colour], others: &[Colour]| {
            let colours = markings.suggest(owned, others);
            colours.iter().map(|&colour| crate::called(&[colour])[0].name).collect::<Vec<_>>()
        };
        let three = names(&all, &[]);
        assert_eq!(three.len(), 3, "{three:?}");
        assert!(three.contains(&ColourName::Brown) && !three.contains(&ColourName::Red), "{three:?}");
        // Only from what somebody has.
        let owned = [ColourName::White, ColourName::Black].map(ColourName::colour);
        let mut both = names(&owned, &[]);
        both.sort();
        assert_eq!(both, [ColourName::White, ColourName::Black]);
        // With what base and name need, there are never more than four.
        let others = [ColourName::Red, ColourName::Blue, ColourName::Green].map(ColourName::colour);
        for count in 0..=3 {
            let mut print = markings.suggest(&all, &others[..count]);
            assert!(!print.is_empty());
            print.extend(&others[..count]);
            print.sort_unstable();
            print.dedup();
            assert!(print.len() <= crate::MOST_FILAMENTS, "{print:?}");
        }
    }

    #[test]
    fn a_speck_is_not_worth_a_filament() {
        let suggested = |size: f32| {
            let is_dark = |at: Vec3| at.x > 35.0 - size && at.y > 16.0 - size && at.z > 60.0 - size;
            let animal = figured(|at| if is_dark(at) { [36; 3] } else { CREAM });
            let markings = found(&animal);
            assert!(markings.found.len() > 1, "it is a marking in any case");
            let owned = [ColourName::Beige, ColourName::Black].map(ColourName::colour);
            markings.suggest(&owned, &[]).len()
        };
        // Three sides of a small cube: less than a hundredth of the animal, or more.
        assert_eq!([suggested(5.0), suggested(12.0)], [1, 2]);
    }

    #[test]
    fn a_model_without_points_has_no_markings() {
        let animal = figured(|_| BROWN);
        let markings = Arc::new(Markings::new(&Mesh::default(), &[], &animal.figure.stand));
        assert!(markings.found.is_empty() && markings.suggest(&[ColourName::Red.colour()], &[]).len() == 1);
        let marked = marked(&animal, &markings);
        assert_eq!((marked.count(), marked.of(marked.fine.nearest(Vec3::ZERO).unwrap())), (0, None));
    }
}
