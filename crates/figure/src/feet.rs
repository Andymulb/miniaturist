//! Finds the feet of a figure, how it has to be tipped to stand on them, and which legs are too short or too long for that.

use std::{collections::BTreeMap, iter::once};

use miniaturist_geometry::{
    Grid, Mesh,
    glam::{IVec3, Vec2, Vec3},
    voxel::surface_cells,
};
use rayon::prelude::*;

/// An end that is alone for at least this part of the figure's height can be a leg.
const LEG: f32 = 0.12;
/// Wider ends are no feet but the underside of something, as part of the figure's height.
const WIDEST_FOOT: f32 = 0.30;
/// Wider ends can be two feet side by side, and may count as an underside once the figure is tipped a little.
const SURE_FOOT: f32 = 0.20;
/// Farther above the floor, an end has nothing to do with standing. As part of the figure's height.
pub(crate) const LOW: f32 = 0.25;
/// Farther above the floor, a foot was raised on purpose. As part of the figure's height.
const REACH: f32 = 0.06;
/// The most that a leg may get longer or shorter, as part of its length.
const STRETCH: f32 = 0.22;
/// Farther, a figure is never tipped by itself, in degrees.
const MOST_TILT: f32 = 25.0;
/// Ends that are this close to the floor touch it, as part of the figure's height. Every base covers more.
const TOUCHES: f32 = 0.015;
/// The same where no base covers it.
const CARRIES: f32 = 0.004;
/// How far the middle may lie beside the feet, as part of the figure's height. The base carries that.
const STEADY: f32 = 0.03;
/// Of so many ends, one is looked at as a foot: four legs, a tail and a snout.
const MOST_FEET: usize = 6;
/// A figure that stands on three feet gets a fourth one down if no leg is farther off then, as part of the figure's height.
/// A paw that is raised on purpose needs more.
const NEARLY: f32 = 0.061;
/// It also gets it down if it leans by so many degrees less then.
const LESS: f32 = 2.0;

/// The surface of a body in cells, each with those points that reach farthest, so that no tip gets lost.
///
/// Every direction can be looked at as the one that points up. All lengths are in the unit of the body.
pub(crate) struct Skin {
    grid: Grid<bool>,
    /// Number of each cell of the grid in the lists below, or [`NONE`].
    number: Vec<u32>,
    middles: Vec<Vec3>,
    /// The numbers of the cells around each cell.
    around: Vec<[u32; 26]>,
    points: Vec<Vec<Vec3>>,
    /// Height of the figure, the measure for what is short, wide or low.
    height: f32,
}

const NONE: u32 = u32::MAX;

/// A part that ends below: a leg, a tail, a snout.
#[derive(Clone)]
struct End {
    /// The figure can stand on it.
    is_foot: bool,
    /// The leg above it stays as it is, because the figure holds it up when it stands by itself.
    is_raised: bool,
    /// Its lowest point.
    tip: Vec3,
    /// How far that is above the lowest point of the whole body.
    gap: f32,
    /// How far it reaches up alone before it joins another part. Infinite if it never does.
    length: f32,
    /// Its extent close to its tip.
    width: f32,
    /// Its points near its lower end.
    points: Vec<Vec3>,
    /// Numbers of the cells that hold them.
    cells: Vec<u32>,
}

/// How a body touches the floor in one direction.
pub(crate) struct Footing {
    /// The direction that points up.
    up: Vec3,
    /// How far the floor is above the lowest point, because legs below it get shorter.
    floor: f32,
    /// The feet, the lowest first.
    pub feet: Vec<Foot>,
    /// How far the lowest wide part ends above the floor, such as the underside of a sitting figure.
    pub underside: Option<f32>,
    /// Its middle lies above what touches the floor.
    pub is_steady: bool,
    /// It stands on at least three feet, on something wide or, if it has no more legs, on one or two feet.
    pub rests: bool,
}

/// The lower end of a leg, or of something that looks like one.
#[derive(Clone)]
pub(crate) struct Foot {
    /// Its lowest point on the body as it was.
    pub tip: Vec3,
    /// How far it ends above the floor once its leg is fitted.
    pub gap: f32,
    /// How much longer its leg gets, or shorter if it is negative.
    pub longer: f32,
    /// Its extent close to its lowest point.
    pub width: f32,
    /// Length of the part of the leg that takes up the difference.
    pub length: f32,
    /// How far the leg reaches up alone.
    alone: f32,
    cells: Vec<u32>,
}

impl Skin {
    /// `height` is the height of the figure. `None` for a body without points.
    pub fn of(body: &Mesh, height: f32) -> Option<Self> {
        /// Number of cells along the longest side.
        const FINE: f32 = 220.0;
        let pitch = body.bounds()?.size().max_element() / FINE;
        // One free layer around everything, so that every cell has 26 others around it.
        let grid = surface_cells(body, pitch, 2).ok()?;
        let set: Vec<usize> = (0..grid.cells.len()).filter(|&i| grid.cells[i]).collect();
        let mut number = vec![NONE; grid.cells.len()];
        (0..).zip(&set).for_each(|(n, &i)| number[i] = n);
        let ways: Vec<IVec3> =
            (0..27).filter(|&i| i != 13).map(|i| IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1)).collect();
        let around = |&i: &usize| {
            let cell = grid.cell(i).as_ivec3();
            std::array::from_fn(|way| number[grid.index((cell + ways[way]).as_uvec3())])
        };
        let mut points = vec![Vec::new(); set.len()];
        for &point in &body.positions {
            let cell = grid.cell_at(point).map(|cell| number[grid.index(cell)]);
            if let Some(cell) = cell.filter(|&cell| cell != NONE) {
                points[cell as usize].push(point);
            }
        }
        points.par_iter_mut().for_each(|points| outermost(points, &ways));
        Some(Self {
            around: set.par_iter().map(around).collect(),
            middles: set.iter().map(|&i| grid.center_at(i)).collect(),
            points,
            grid,
            number,
            height,
        })
    }

    /// The lowest and the highest place if `up` points up.
    fn extent(&self, up: Vec3) -> [f32; 2] {
        let heights = self.points.par_iter().flatten().map(|point| point.dot(up));
        let nothing = || [f32::INFINITY, f32::NEG_INFINITY];
        let all = heights.fold(nothing, |[low, high], z| [low.min(z), high.max(z)]);
        all.reduce(nothing, |a, b| [a[0].min(b[0]), a[1].max(b[1])])
    }

    /// All parts that end below, the lowest first. Those shorter than `least` are bumps.
    ///
    /// The surface is flooded from below. Each new pool is an end, and where two pools meet, the higher end joins the
    /// lower one.
    fn ends(&self, up: Vec3, least: f32) -> Vec<End> {
        let floor = self.extent(up)[0];
        let lowest = |points: &[Vec3]| points.iter().map(|point| point.dot(up)).fold(f32::INFINITY, f32::min);
        let level = |cell: usize| match lowest(&self.points[cell]) {
            level if level.is_finite() => level,
            // Large triangles cross cells without a point in them.
            _ => self.middles[cell].dot(up).max(floor),
        };
        let level: Vec<f32> = (0..self.points.len()).into_par_iter().map(level).collect();
        let below = |a: u32, b: u32| level[a as usize].total_cmp(&level[b as usize]).then(a.cmp(&b));
        let mut order: Vec<u32> = (0..level.len() as u32).collect();
        order.par_sort_unstable_by(|&a, &b| below(a, b));

        // Each pool is named after its lowest cell. A cell that is still dry has no pool.
        let mut pool = vec![NONE; level.len()];
        let mut lengths = BTreeMap::new();
        for &cell in &order {
            pool[cell as usize] = cell;
            for &near in self.around[cell as usize].iter().filter(|&&near| near != NONE) {
                if pool[near as usize] == NONE {
                    continue;
                }
                let (a, b) = (pool_of(&mut pool, cell), pool_of(&mut pool, near));
                if a == b {
                    continue;
                }
                let (low, high) = if below(a, b).is_lt() { (a, b) } else { (b, a) };
                let length = |end: u32| level[cell as usize] - level[end as usize];
                if length(high) >= least {
                    // From here on, the lower one isn't alone either.
                    lengths.entry(high).or_insert(length(high));
                    lengths.entry(low).or_insert(length(low));
                }
                pool[high as usize] = low;
            }
        }
        let Some(&first) = order.first() else { return Vec::new() };
        lengths.entry(first).or_insert(f32::INFINITY);
        let mut ends: Vec<End> = lengths
            .into_iter()
            .map(|(cell, length)| {
                let bottom = level[cell as usize];
                let high = bottom + movable(length, self.height);
                let cells = self.flood(cell, |cell| level[cell as usize] < high);
                let points: Vec<Vec3> =
                    cells.iter().flat_map(|&cell| &self.points[cell as usize]).copied().collect();
                let tip = lowest_of(&points, up).unwrap_or(self.middles[cell as usize]);
                let bottom = tip.dot(up);
                let width = self.width(&points, tip, up);
                let is_foot = is_leg(length, width, self.height);
                End { is_foot, is_raised: false, tip, gap: bottom - floor, length, width, points, cells }
            })
            .collect();
        ends.sort_by(|a, b| a.gap.total_cmp(&b.gap));
        ends
    }

    /// The cells that hang together with one of them, as far as they are wanted, in the order of their numbers.
    fn flood(&self, from: u32, is_wanted: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut found = std::collections::BTreeSet::from([from]);
        let mut open = vec![from];
        while let Some(cell) = open.pop() {
            for &near in &self.around[cell as usize] {
                if near != NONE && is_wanted(near) && found.insert(near) {
                    open.push(near);
                }
            }
        }
        found.into_iter().collect()
    }

    /// Everything that ends below and is more than a bump, however high.
    fn all_ends(&self, up: Vec3) -> Vec<End> {
        /// Shorter ends are bumps, as part of the figure's height.
        const BUMP: f32 = 0.08;
        self.ends(up, BUMP * self.height)
    }

    /// The ends that are close enough to the floor to have to do with standing.
    fn low_ends(&self, up: Vec3) -> Vec<End> {
        let mut ends = self.all_ends(up);
        ends.retain(|end| end.gap <= LOW * self.height);
        ends
    }

    /// The feet of a footing if another direction points up. Whatever else ends below is none.
    fn followed(&self, before: &Footing, up: Vec3) -> Vec<End> {
        let lowest = self.extent(up)[0];
        let follow = |foot: &Foot| {
            let points: Vec<Vec3> =
                foot.cells.iter().flat_map(|&cell| &self.points[cell as usize]).copied().collect();
            let tip = lowest_of(&points, up).unwrap_or(foot.tip);
            End {
                is_foot: true,
                is_raised: before.rests && foot.gap > TOUCHES * self.height,
                tip,
                gap: tip.dot(up) - lowest,
                length: foot.alone,
                width: self.width(&points, tip, up),
                points,
                cells: foot.cells.clone(),
            }
        };
        let mut ends: Vec<End> = before.feet.iter().map(follow).collect();
        let is_known = |end: &End| {
            let holds_tip = |&cell: &u32| self.points[cell as usize].contains(&end.tip);
            end.cells
                .iter()
                .find(|cell| holds_tip(cell))
                .is_some_and(|cell| before.feet.iter().any(|foot| foot.cells.binary_search(cell).is_ok()))
        };
        let others = self.low_ends(up).into_iter().filter(|end| !is_known(end));
        ends.extend(others.map(|end| End { is_foot: false, ..end }));
        ends.sort_by(|a, b| a.gap.total_cmp(&b.gap));
        ends
    }

    /// Extent of an end close to its tip.
    fn width(&self, points: &[Vec3], tip: Vec3, up: Vec3) -> f32 {
        let sole = points.iter().filter(|point| (**point - tip).dot(up) < TOUCHES * self.height);
        sole.map(|&point| (point - tip).reject_from(up).length()).fold(0.0, f32::max)
    }

    /// Whether the figure stands: at least three legs or something wide touch the floor, and its middle lies above them.
    fn is_steady(&self, up: Vec3, ends: &[End]) -> bool {
        let touching = ends.iter().filter(|end| end.gap < TOUCHES * self.height);
        let feet = touching.map(|end| match is_leg(end.length, end.width, self.height) {
            true if end.width > SURE_FOOT * self.height => 2,
            true => 1,
            false => 3,
        });
        if feet.sum::<usize>() < 3 {
            return false;
        }
        self.support(up, &[], 0.0, TOUCHES) > -STEADY * self.height
    }

    /// How far the middle lies inside of what touches a floor, seen from above: feet that reach it once their legs are
    /// fitted, and everything else within a part of the figure's height. Negative if it lies beside that.
    fn support(&self, up: Vec3, ends: &[End], floor: f32, touches: f32) -> f32 {
        let floor_at = self.extent(up)[0] + floor;
        let (x, y) = up.any_orthonormal_pair();
        let from_above = |place: Vec3| Vec2::new(place.dot(x), place.dot(y));
        let low =
            self.points.iter().flatten().filter(|point| point.dot(up) < floor_at + touches * self.height);
        let is_sure = |end: &&End| end.is_foot && end.width <= SURE_FOOT * self.height;
        let feet = ends.iter().filter(is_sure).filter(|end| end.reaches(floor, self.height));
        let soles = feet.flat_map(|end| {
            end.points.iter().filter(|point| (**point - end.tip).dot(up) < TOUCHES * self.height)
        });
        let held: Vec<Vec2> = low.chain(soles).map(|&point| from_above(point)).collect();
        let middle = from_above(self.middles.iter().sum::<Vec3>() / self.middles.len() as f32);
        let reach = |i: u32| {
            let way = Vec2::from_angle((5.0 * i as f32).to_radians());
            held.iter().map(|&place| (place - middle).dot(way)).fold(f32::MIN, f32::max)
        };
        (0..72).map(reach).fold(f32::MAX, f32::min)
    }

    /// The direction that has to point up so that a figure stands on its feet, if `Z` doesn't do and another one does.
    ///
    /// Some of its legs can be raised on purpose. So it tries all groups of at least three, and takes the direction in which
    /// most feet can stand. `came` pointed up in the raw model: whoever raises a paw doesn't lean for it.
    pub fn upright(&self, came: Vec3) -> Option<Vec3> {
        let height = self.height;
        let ends = self.all_ends(Vec3::Z);
        // A figure that is tipped far holds some of its feet high up.
        let legs: Vec<&End> = ends.iter().filter(|end| end.is_foot).take(MOST_FEET).collect();
        let is_low = |end: &&End| end.gap <= LOW * height;
        let low: Vec<End> = ends.iter().filter(is_low).cloned().collect();
        let is_steady = self.is_steady(Vec3::Z, &low);
        let (now, floor) = if is_steady {
            (standing(&low, 0.0, height), 0.0)
        } else {
            level(&low, height).unwrap_or((0, 0.0))
        };
        let lies = low.iter().any(|end| !end.is_foot && end.gap <= TOUCHES * height);
        if legs.len() < 3 || is_steady && (now > 3 || lies) {
            return None;
        }
        let support = self.support(Vec3::Z, &low, floor, CARRIES);
        let groups = (0u32..1 << legs.len()).filter(|group| group.count_ones() >= 3);
        let groups: Vec<Vec<&End>> = groups
            .map(|group| (0..legs.len()).filter(|i| group >> i & 1 == 1).map(|i| legs[i]).collect())
            .collect();
        let tried = groups.par_iter().filter_map(|legs| {
            let (up, effort) = floor_under(legs, height)?;
            let ends = self.low_ends(up);
            let floor = self.floor(&ends, self.is_steady(up, &ends));
            let count = standing(&ends, floor, height);
            let leans_less = || came.angle_between(up) + LESS.to_radians() < came.angle_between(Vec3::Z);
            let is_better = if is_steady {
                count > now && (farthest(&ends, floor, height) <= NEARLY * height || leans_less())
            } else {
                count >= now.max(3)
            };
            // What carried the figure before has to go on doing so.
            let carries = || self.support(up, &ends, floor, CARRIES) >= support.min(0.0);
            (is_better && carries()).then_some((count, effort, up))
        });
        let tried: Vec<(usize, f32, Vec3)> = tried.collect();
        let best = tried.into_iter().reduce(|best, next| {
            let is_better = next.0 > best.0 || (next.0 == best.0 && next.1 < best.1);
            if is_better { next } else { best }
        });
        best.map(|(_, _, up)| up)
    }

    /// Height of the figure if `up` points up and its legs are fitted.
    pub fn height(&self, up: Vec3) -> f32 {
        let floor = self.footing(up, Some(0.0), None).floor;
        if up == Vec3::Z {
            return self.height - floor;
        }
        let [low, high] = self.extent(up);
        high - low - floor
    }

    /// How the body touches the floor if `up` points up. Legs are fitted if they are off by more than `tolerance`; without
    /// one, they stay as they are. Its feet are the same as `before`, or it looks for them. If the figure doesn't
    /// rest on them, that finds them at any height.
    pub fn footing(&self, up: Vec3, tolerance: Option<f32>, before: Option<&Footing>) -> Footing {
        let height = self.height;
        let ends = before.map_or_else(|| self.all_ends(up), |before| self.followed(before, up));
        let is_low = |end: &&End| end.gap <= LOW * height;
        let low: Vec<End> = ends.iter().filter(is_low).cloned().collect();
        let was_steady = self.is_steady(up, &low);
        let floor = if tolerance.is_some() { self.floor(&low, was_steady) } else { 0.0 };
        let fitted = if tolerance.is_some() { &low[..] } else { &[] };
        let is_steady = was_steady || self.support(up, fitted, floor, TOUCHES) > -STEADY * height;
        let wide = low.iter().filter(|end| !is_leg(end.length, end.width, height));
        let underside = wide.map(|end| end.gap - floor).reduce(f32::min);
        let is_wide = underside.is_some_and(|gap| gap <= TOUCHES * height);
        // On two feet, a bird is steady and a dog has fallen backwards.
        let rests = standing(&low, floor, height) > 2
            || is_steady && (is_wide || ends.iter().filter(|end| end.is_foot).count() < 3);
        let ends = if rests && before.is_none() { low } else { ends };
        let feet: Vec<End> = ends.into_iter().filter(|end| end.is_foot).collect();
        // A single end is as likely a tail.
        let tolerance = tolerance.filter(|_| feet.len() > 1);
        let feet = feet.into_iter().map(|leg| {
            let gap = leg.gap - floor;
            // Nothing may stay below the floor.
            let is_off = tolerance.is_some_and(|tolerance| gap < 0.0 || gap > tolerance);
            let is_fitted = is_off && leg.reaches(floor, height);
            Foot {
                tip: leg.tip,
                gap: if is_fitted { 0.0 } else { gap.max(0.0) },
                longer: if is_fitted { gap } else { 0.0 },
                width: leg.width,
                length: movable(leg.length, height),
                alone: leg.length,
                cells: leg.cells,
            }
        });
        Footing { up, floor, feet: feet.collect(), underside, is_steady, rests }
    }

    /// How far above the lowest point the floor is once legs are fitted. What stands already is the floor, unless a fourth
    /// foot nearly touches it.
    fn floor(&self, ends: &[End], is_steady: bool) -> f32 {
        let Some((count, floor)) = level(ends, self.height) else { return 0.0 };
        let now = standing(ends, 0.0, self.height);
        let is_near = now == 3 && count > now && farthest(ends, floor, self.height) <= NEARLY * self.height;
        if is_steady && !is_near { 0.0 } else { floor }
    }

    /// Makes the legs of the body longer or shorter, as a footing says.
    pub fn fit_legs(&self, body: &mut Mesh, footing: &Footing) {
        let mut foot_of = vec![NONE; self.points.len()];
        for (number, foot) in (0..).zip(&footing.feet).filter(|(_, foot)| foot.longer != 0.0) {
            foot.cells.iter().for_each(|&cell| foot_of[cell as usize] = number);
        }
        body.positions.par_iter_mut().for_each(|point| {
            let cell = self.grid.cell_at(*point).map(|cell| self.number[self.grid.index(cell)]);
            let foot = cell.filter(|&cell| cell != NONE).map(|cell| foot_of[cell as usize]);
            if let Some(foot) = foot.and_then(|foot| footing.feet.get(foot as usize)) {
                let above = (*point - foot.tip).dot(footing.up);
                *point -= footing.up * foot.longer * share(above / foot.length);
            }
        });
    }

    /// The places that move with a foot, on the body as it was.
    pub fn points_of<'a>(&'a self, foot: &'a Foot) -> impl Iterator<Item = Vec3> + 'a {
        foot.cells.iter().flat_map(|&cell| {
            self.points[cell as usize].iter().copied().chain(once(self.middles[cell as usize]))
        })
    }

    /// Edge length of a cell.
    pub fn pitch(&self) -> f32 {
        self.grid.pitch
    }
}

/// How much of the move of a foot a place takes part in. `above` is its height above the sole, as part of the leg that can
/// move. The foot keeps its shape, and the leg above it takes up the difference.
pub(crate) fn share(above: f32) -> f32 {
    /// Height of the foot.
    const WHOLE: f32 = 0.2;
    let up = ((above - WHOLE) / (1.0 - WHOLE)).clamp(0.0, 1.0);
    1.0 - up * up * (3.0 - 2.0 * up)
}

/// How much of a leg takes up the difference if its foot moves, from below. The rest of it is as likely a part of the body.
fn movable(length: f32, height: f32) -> f32 {
    0.7 * length.min(0.25 * height)
}

/// Keeps those points of a cell that reach farthest in some directions. A raw model has far more than are needed to tell
/// where a leg ends.
fn outermost(points: &mut Vec<Vec3>, ways: &[IVec3]) {
    if points.len() <= ways.len() {
        return;
    }
    let farthest = |way: &IVec3| {
        let way = way.as_vec3();
        points.iter().copied().max_by(|a, b| a.dot(way).total_cmp(&b.dot(way)))
    };
    let mut kept: Vec<Vec3> = ways.iter().filter_map(farthest).collect();
    kept.dedup();
    *points = kept;
}

fn lowest_of(points: &[Vec3], up: Vec3) -> Option<Vec3> {
    points.iter().copied().min_by(|a, b| a.dot(up).total_cmp(&b.dot(up)))
}

/// The pool that a cell belongs to by now.
fn pool_of(pool: &mut [u32], mut cell: u32) -> u32 {
    while pool[cell as usize] != cell {
        pool[cell as usize] = pool[pool[cell as usize] as usize];
        cell = pool[cell as usize];
    }
    cell
}

/// Whether an end looks like a leg of a figure of this height.
fn is_leg(length: f32, width: f32, height: f32) -> bool {
    length >= LEG * height && width <= WIDEST_FOOT * height
}

impl Foot {
    /// Whether this is the same foot, maybe while another direction points up.
    pub fn is(&self, other: &Self) -> bool {
        self.cells == other.cells
    }
}

impl End {
    /// How far its foot can be moved up or down.
    fn reach(&self, height: f32) -> f32 {
        /// Longer ones begin in the body.
        const LONGEST: f32 = 0.4;
        if self.is_raised {
            return 0.0;
        }
        (REACH * height).min(STRETCH * self.length.min(LONGEST * height))
    }

    /// Whether its foot can be moved to a floor that lies this far above the lowest point.
    fn reaches(&self, floor: f32, height: f32) -> bool {
        (self.gap - floor).abs() <= self.reach(height) + 1e-6
    }
}

/// How many feet can stand on a floor that lies this far above the lowest point.
fn standing(ends: &[End], floor: f32, height: f32) -> usize {
    ends.iter().filter(|end| end.is_foot && end.reaches(floor, height)).count()
}

/// How far above the lowest point the highest of these feet ends.
fn farthest(ends: &[End], floor: f32, height: f32) -> f32 {
    let feet = ends.iter().filter(|end| end.is_foot && end.reaches(floor, height));
    feet.map(|end| end.gap).fold(0.0, f32::max)
}

/// How many feet can stand, and how far above the lowest point the floor has to be for that. The lowest legs only get
/// shorter if the others can't get long enough.
fn level(ends: &[End], height: f32) -> Option<(usize, f32)> {
    let legs = ends.iter().filter(|end| end.is_foot);
    let floors = once(0.0).chain(legs.map(|leg| (leg.gap - leg.reach(height)).max(0.0)));
    // Whatever is lower has to be a leg that can get shorter.
    let works = |floor: &f32| {
        ends.iter().all(|end| end.gap >= *floor || (end.is_foot && end.reaches(*floor, height)))
    };
    let floors = floors.filter(works).map(|floor| (standing(ends, floor, height), floor));
    floors.max_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)))
}

/// The direction in which a floor under some legs points up, and how much it takes to get there. `None` if the figure would
/// have to be tipped too far.
///
/// A leg that is off by 2 % of the height weighs as much as a tilt of 8 degrees along the body or 4 degrees to the side:
/// photos are taken from above, so models come tipped forwards or backwards, but hardly ever to the side.
fn floor_under(legs: &[&End], height: f32) -> Option<(Vec3, f32)> {
    const WRONG: f32 = 0.02;
    const TILT: f32 = 8.0;
    const SIDEWAYS: f32 = 4.0;
    let wrong = WRONG * height;
    let stiffness = (wrong / TILT.to_radians()).powi(2);
    let (mut up, mut effort) = (Vec3::Z, 0.0);
    // Another tilt brings other points of the soles down.
    for _ in 0..8 {
        let tips: Vec<Vec3> = legs.iter().filter_map(|leg| lowest_of(&leg.points, up)).collect();
        let middle = tips.iter().sum::<Vec3>() / tips.len() as f32;
        let sum = |part: fn(Vec3) -> f32| tips.iter().map(|&tip| part(tip - middle)).sum::<f32>();
        let (xx, yy) = (sum(|p| p.x * p.x) + stiffness, sum(|p| p.y * p.y) + SIDEWAYS * stiffness);
        let (xy, xz, yz) = (sum(|p| p.x * p.y), sum(|p| p.x * p.z), sum(|p| p.y * p.z));
        let det = xx * yy - xy * xy;
        let slope = Vec2::new(xz * yy - yz * xy, yz * xx - xz * xy) / det;
        up = Vec3::new(-slope.x, -slope.y, 1.0).normalize();
        let off: f32 = tips.iter().map(|&tip| ((tip - middle).dot(up) / wrong).powi(2)).sum();
        let [along, across] = [slope.x, slope.y].map(|slope| (slope.atan().to_degrees() / TILT).powi(2));
        effort = off + along + SIDEWAYS * across;
    }
    let is_possible = up.is_finite() && up.angle_between(Vec3::Z).to_degrees() <= MOST_TILT;
    is_possible.then_some((up, effort))
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, sync::Arc};

    use miniaturist_geometry::{
        glam::{Affine3A, vec2, vec3},
        solid::union,
    };

    use crate::{
        Cure, Figure, FindingKind, FootState, Maker, Note, Part, Placement, Recipe, Repair, Spot, Step,
        shapes::{LEGS, ball, block, on_legs, raw, rod},
    };

    use super::*;

    /// The height at which [`on_legs`] is as large as it was built.
    const HEIGHT: f32 = 74.0;

    fn recipe() -> Recipe {
        Recipe { height_mm: HEIGHT, ..Recipe::default() }
    }

    fn tipped(tip_lengthwise: f32, tip_sideways: f32) -> Recipe {
        let placement = Placement { tip_lengthwise, tip_sideways, ..Placement::default() };
        Recipe { placement, ..recipe() }
    }

    /// The usual animal, with its legs ending at these heights.
    fn animal(ends: [f32; 4]) -> Mesh {
        on_legs(&LEGS.iter().copied().zip(ends).collect::<Vec<_>>())
    }

    fn maker(solid: &Mesh) -> Maker {
        Maker::new(Arc::new(raw(solid)))
    }

    fn make(maker: &mut Maker, recipe: &Recipe) -> Figure {
        maker.make(recipe, &|_| true).unwrap()
    }

    fn count(figure: &Figure, state: FootState) -> usize {
        figure.standing.feet.iter().filter(|foot| foot.state == state).count()
    }

    /// How many feet stand, hang and are raised.
    fn states(figure: &Figure) -> [usize; 3] {
        [FootState::Stands, FootState::Hangs, FootState::Raised].map(|state| count(figure, state))
    }

    /// The lowest place of the printed figure above its base around each foot, without the soles inside of the base.
    fn touches_the_base(figure: &Figure) -> bool {
        figure.standing.feet.iter().filter(|foot| foot.state == FootState::Stands).all(|foot| {
            let is_leg = |p: &&Vec3| {
                (p.x - foot.at.x).hypot(p.y - foot.at.y) < 10.0 && (3.9..5.5).contains(&p.z) && p.z != 4.0
            };
            figure.finished.positions.iter().any(|p| is_leg(&p))
        })
    }

    #[test]
    fn a_short_leg_gets_longer() {
        let figure = make(&mut maker(&animal([0.0, 0.0, 0.0, 3.0])), &recipe());
        assert_eq!(states(&figure), [4, 0, 0], "{:?}", figure.standing);
        assert!(touches_the_base(&figure) && figure.report.findings.is_empty(), "{:?}", figure.report);
        let longer: Vec<f32> = figure.standing.feet.iter().map(|foot| foot.longer).collect();
        assert!((longer.iter().sum::<f32>() - 3.0).abs() < 0.3, "{longer:?}");
        let [Note::LegsFitted { longer, shorter: 0.0 }] = figure.notes[..] else {
            panic!("{:?}", figure.notes)
        };
        assert!((longer - 3.0).abs() < 0.3, "{longer}");
        assert!((figure.stand.height_mm - HEIGHT).abs() < 1e-3);
    }

    #[test]
    fn a_leg_that_was_raised_on_purpose_stays() {
        let figure = make(&mut maker(&animal([0.0, 0.0, 0.0, 12.0])), &recipe());
        assert_eq!(states(&figure), [3, 0, 1], "{:?}", figure.standing);
        let [Note::RaisedFoot { at, above }] = figure.notes[..] else { panic!("{:?}", figure.notes) };
        assert!((above - 11.0).abs() < 0.4, "{above}");
        let place = figure.stand.place(at);
        let raised = figure.standing.feet.iter().find(|foot| foot.state == FootState::Raised).unwrap();
        assert!((place.z - 4.0 - above).abs() < 0.1 && place.distance(raised.at) < 0.1, "{place}");
        assert!(raised.at.x > 0.0 && raised.at.y > 0.0, "{raised:?}");
        assert!(figure.report.passed, "{:?}", figure.report);
    }

    #[test]
    fn a_tipped_model_with_bent_legs_stands_on_all_of_them() {
        let mut model = animal([0.0, 0.0, 3.0, 0.0]);
        model.transform(Affine3A::from_rotation_y(12f32.to_radians()));
        let figure = make(&mut maker(&model), &recipe());
        assert_eq!(states(&figure), [4, 0, 0], "{:?}", figure.standing);
        assert!(touches_the_base(&figure) && figure.report.findings.is_empty(), "{:?}", figure.report);
        assert!((figure.standing.tipped_degrees - 12.0).abs() < 3.0, "{}", figure.standing.tipped_degrees);
        // It is as high as the recipe says once it stands.
        let height = figure.report.size.z - 3.0;
        assert!((height - HEIGHT).abs() < 0.5, "{height}");
    }

    /// The model as a photo from above often gives it.
    fn leaning(mut model: Mesh, degrees: f32) -> Mesh {
        model.transform(Affine3A::from_rotation_y(degrees.to_radians()));
        model
    }

    #[test]
    fn a_foot_that_nearly_reaches_the_ground_is_set_down() {
        for (ends, degrees) in [([0.0, 5.8, 6.8, 5.5], -8.0), ([4.1, 0.0, 2.2, 3.4], 9.5)] {
            let figure = make(&mut maker(&leaning(animal(ends), degrees)), &recipe());
            assert_eq!(states(&figure), [4, 0, 0], "{:?}", figure.standing);
            let tipped = figure.standing.tipped_degrees;
            assert!((tipped - degrees.abs()).abs() < 6.0, "{tipped} instead of {degrees}");
        }
        for raised in [9.0, 18.0] {
            let figure = make(&mut maker(&animal([0.0, 0.0, 0.0, raised])), &recipe());
            assert_eq!((states(&figure), figure.stand.tip), ([3, 0, 1], Default::default()));
        }
    }

    #[test]
    fn a_figure_that_leans_far_stands_or_is_reported() {
        for degrees in [24.0, 28.0, 35.0, -24.0, -35.0] {
            let figure = make(&mut maker(&leaning(animal([0.0; 4]), degrees)), &recipe());
            let is_reported = figure.report.findings.iter().any(|it| it.kind == FindingKind::NotOnFeet);
            let is_told = figure.notes.iter().any(|note| matches!(note, Note::NotLevelled { .. }));
            let stands = states(&figure) == [4, 0, 0] && figure.standing.tipped_degrees > 20.0;
            assert_eq!((is_reported, is_told), (!stands, !stands), "{degrees}: {:?}", figure.standing);
            assert!(stands || degrees.abs() > 25.0, "{degrees}: {:?}", figure.standing);
            assert!(stands || !figure.notes.iter().any(|note| matches!(note, Note::LegsFitted { .. })));
        }
        // A sitting one has fallen on its back.
        let sitting = [
            block(vec3(-20.0, -14.0, 0.0), vec3(4.0, 14.0, 30.0)),
            block(vec3(-6.0, -8.0, 20.0), vec3(22.0, 8.0, 60.0)),
            rod(vec2(18.0, -5.0), [0.0, 30.0], 3.0),
            rod(vec2(18.0, 5.0), [0.0, 30.0], 3.0),
        ];
        let sitting = union(&sitting.each_ref()).unwrap();
        let figure = make(&mut maker(&leaning(sitting, -24.0)), &recipe());
        assert!(!figure.standing.is_flat, "{:?}", figure.standing);
        assert!(
            figure.report.findings.iter().any(|it| it.kind == FindingKind::NotOnFeet),
            "{:?}",
            figure.standing
        );
    }

    #[test]
    fn without_a_base_a_figure_that_stands_isnt_tipped_over() {
        // Its hind feet are one, and a paw is a little above the ground.
        let hind = block(vec3(-30.0, -10.0, 0.0), vec3(-20.0, 10.0, 40.0));
        let model = union(&[&animal([20.0, 20.0, 0.0, 2.2]), &hind]).unwrap();
        let mut recipe = recipe();
        recipe.base.shape = crate::BaseShape::None;
        let figure = make(&mut maker(&model), &recipe);
        assert!(figure.report.passed && figure.standing.tipped_degrees < 1.5, "{:?}", figure.standing);
    }

    #[test]
    fn whoever_tips_a_figure_tips_the_same_feet() {
        // Its head hangs lower than its raised feet do later.
        let head =
            [rod(vec2(48.0, 0.0), [16.0, 50.0], 5.0), block(vec3(10.0, -5.0, 42.0), vec3(50.0, 5.0, 52.0))];
        let model = union(&[&animal([0.0; 4]), &head[0], &head[1]]).unwrap();
        let mut maker = maker(&model);
        assert_eq!(states(&make(&mut maker, &recipe()))[..2], [4, 0]);
        for degrees in [24.0, 18.0, 12.0] {
            let figure = make(&mut maker, &tipped(degrees, 0.0));
            let feet = &figure.standing.feet;
            assert!(feet.iter().filter(|foot| foot.state != FootState::Raised).count() == 4, "{feet:?}");
            assert!(feet.iter().all(|foot| foot.state != FootState::Hangs || foot.at.x < 0.0), "{feet:?}");
        }
        assert!(count(&make(&mut maker, &tipped(24.0, 0.0)), FootState::Hangs) >= 2);
        // Left as it came, all feet that would stand are missed.
        let mut maker = self::maker(&leaning(animal([0.0; 4]), 12.0));
        let placement = Placement { level: false, ..Placement::default() };
        let figure = make(&mut maker, &Recipe { placement, ..recipe() });
        assert_eq!(states(&figure), [2, 2, 0], "{:?}", figure.standing);
        assert!(figure.standing.feet.iter().all(|foot| foot.state != FootState::Hangs || foot.gap > 0.04));
        assert!(!figure.report.passed);
    }

    /// An animal so narrow that it falls on its side as a stiff body, in the middle of a step. It came tipped forwards.
    fn walking() -> Mesh {
        let legs = [
            (vec2(-26.0, -3.0), 0.0),
            (vec2(-12.0, 3.0), 0.0),
            (vec2(10.0, -3.0), 0.0),
            (vec2(24.0, 3.0), 0.0),
        ];
        let mut model = on_legs(&legs);
        model.append(&block(vec3(-20.0, -3.0, 55.0), vec3(24.0, 3.0, 70.0)));
        let mut model = union(&[&model]).unwrap();
        model.positions.iter_mut().for_each(|p| p.y *= 0.6);
        model.transform(Affine3A::from_rotation_y(10f32.to_radians()));
        model
    }

    #[test]
    fn a_narrow_animal_doesnt_fall_on_its_side() {
        let model = Arc::new(raw(&walking()));
        let figure = make(&mut Maker::new(model.clone()), &recipe());
        assert_eq!(states(&figure), [4, 0, 0], "{:?} {:?}", figure.standing, figure.notes);
        assert!(
            !figure.notes.iter().any(|note| matches!(note, Note::NotLevelled { .. })),
            "{:?}",
            figure.notes
        );
        let up = figure.stand.way().transform_vector3(figure.stand.from_model.transform_vector3(Vec3::X));
        assert!((up.z / up.length()).asin().to_degrees().abs() - 10.0 < 2.0, "{up}");
        // A draft stands like the figure that would come out of it.
        let way = crate::stance(&model).unwrap();
        let same = way.transform_vector3(Vec3::X).normalize();
        assert!(same.distance(up.normalize()) < 1e-3, "{same} instead of {up}");
        let mut draft = Mesh::clone(&model);
        draft.transform(way);
        let bounds = draft.bounds().unwrap();
        assert!(bounds.min.z.abs() < 1e-4 && (bounds.size().z - 1.0).abs() < 1e-4, "{bounds:?}");
    }

    #[test]
    fn a_tail_stays_in_the_air() {
        let tail = rod(vec2(-28.0, 0.0), [14.0, 40.0], 1.8);
        let figure = make(&mut maker(&union(&[&animal([0.0; 4]), &tail]).unwrap()), &recipe());
        assert_eq!((states(&figure), figure.stand.legs.len()), ([4, 0, 1], 0), "{:?}", figure.standing);
        assert!(figure.report.passed, "{:?}", figure.report);
    }

    #[test]
    fn what_has_no_legs_stands_as_it_is() {
        let small = Recipe { height_mm: 25.0, ..recipe() };
        let cube = block(Vec3::ZERO, vec3(30.0, 20.0, 20.0));
        let figure = make(&mut maker(&cube), &small);
        assert!(figure.standing.is_flat && figure.standing.feet.is_empty(), "{:?}", figure.standing);
        assert_eq!((figure.stand.tip, &figure.notes[..]), (Default::default(), &[][..]));
        for solid in [ball(Vec3::ZERO, 20.0), on_legs(&[(Vec2::ZERO, 0.0)])] {
            let figure = make(&mut maker(&solid), &small);
            assert!(figure.stand.legs.is_empty(), "{:?}", figure.standing);
            assert!(!figure.report.findings.iter().any(|it| it.kind == FindingKind::NotOnFeet));
        }
        // Of two legs, one gets longer.
        let figure = make(&mut maker(&on_legs(&[(vec2(-20.0, 0.0), 0.0), (vec2(20.0, 0.0), 2.0)])), &small);
        assert_eq!(states(&figure), [2, 0, 0], "{:?}", figure.standing);
    }

    #[test]
    fn a_large_figure_stands_as_well_and_depth_changes_no_leg() {
        // 2 mm at this height. That is less than 1 % of it.
        let mut maker = maker(&animal([0.0, 0.0, 0.0, 2.0 / 300.0 * HEIGHT]));
        let mut legs = Vec::new();
        for sink_mm in [1.0, 2.0, 3.0] {
            let mut recipe = Recipe { height_mm: 300.0, ..Recipe::default() };
            recipe.base.sink_mm = sink_mm;
            let figure = make(&mut maker, &recipe);
            assert_eq!(states(&figure), [4, 0, 0], "{:?}", figure.standing);
            legs.push(figure.stand.legs);
        }
        assert!((legs[0][0].longer - 2.0).abs() < 1.0, "{legs:?}");
        assert!(legs.iter().all(|other| *other == legs[0]), "{legs:?}");
    }

    #[test]
    fn a_foot_in_the_air_is_told_and_set_down_again() {
        let mut maker = maker(&animal([0.0; 4]));
        let alone = make(&mut maker, &recipe());
        assert_eq!((states(&alone), &alone.notes[..]), ([4, 0, 0], &[][..]));
        let mut recipe =
            Recipe { base: crate::Base { sink_mm: 1.5, ..Default::default() }, ..tipped(16.0, 0.0) };
        let figure = make(&mut maker, &recipe);
        // The front goes down, so the hind feet hang.
        assert_eq!(states(&figure), [2, 2, 0], "{:?}", figure.standing);
        let hanging = figure.standing.feet.iter().filter(|foot| foot.state == FootState::Hangs);
        assert!(
            hanging.clone().all(|foot| foot.at.x < 0.0 && (3.0..12.0).contains(&foot.gap)),
            "{:?}",
            figure.standing
        );
        let finding = &figure.report.findings[0];
        let FindingKind::FootHangs { feet: 2, gap } = finding.kind else { panic!("{:?}", figure.report) };
        assert!((finding.at.z - 4.0 - gap).abs() < 0.05, "{finding:?}");
        assert_eq!((figure.report.passed, finding.suggestion), (false, Some(Cure::Fit(Part::Stand))));
        // Neither its size nor what a photo should show changes.
        assert_eq!(figure.stand.height_mm, alone.stand.height_mm);
        assert_eq!(figure.subject, alone.subject);
        assert_eq!(recipe.by_hand(), [Part::Stand]);
        recipe.fit(Part::Stand);
        assert_eq!((recipe.placement.is_automatic(), recipe.base.sink_mm), (true, 1.5));
        assert!(make(&mut maker, &recipe).report.passed);
        // Lying on its nose, it holds its feet far above the base, but they are still missed.
        let far = make(&mut maker, &tipped(45.0, 0.0));
        assert!(count(&far, FootState::Hangs) >= 2, "{:?}", far.standing);
        // As it came, which is the same here.
        let placement = Placement { level: false, ..Placement::default() };
        assert_eq!(states(&make(&mut maker, &Recipe { placement, ..self::recipe() })), [4, 0, 0]);
    }

    #[test]
    fn spots_stay_on_a_tipped_figure_with_fitted_legs() {
        let mut maker = maker(&animal([0.0, 0.0, 0.0, 3.0]));
        let mut recipe = tipped(4.0, -3.0);
        recipe.placement.turn = 40.0;
        let figure = make(&mut maker, &recipe);
        assert!(!figure.stand.legs.is_empty(), "{:?}", figure.standing);
        // On legs, foot and body.
        let mut farthest = 0.0f32;
        for i in 0..400 {
            let at = LEGS[i % 4] + vec2((i as f32).sin(), (i as f32).cos()) * 4.0;
            let spot = Spot::from_mm(at.extend((i as f32 * 0.17) % 60.0), HEIGHT);
            let back = figure.stand.spot(figure.stand.place(spot));
            farthest = farthest.max(back.to_mm(HEIGHT).distance(spot.to_mm(HEIGHT)));
        }
        assert!(farthest < 0.2, "{farthest} mm");
        // The place of a foot on the subject leads to the foot of the print.
        for foot in &figure.standing.feet {
            let nearest = figure.nearest(foot.at);
            assert!(nearest.distance(foot.at) < 1.0, "{nearest} instead of {}", foot.at);
        }
        let back = figure.stand.on_subject(figure.stand.on_finished(vec3(10.0, 5.0, 50.0)));
        assert!(back.distance(vec3(10.0, 5.0, 50.0)) < 1e-3, "{back}");
    }

    #[test]
    fn a_suggested_repair_cures_a_tipped_figure() {
        // One leg is thin above the foot, and it is also too short.
        let legs = [animal([0.0, 0.0, 0.0, 30.0]), rod(LEGS[3], [3.0, 34.0], 0.9)];
        let mut model = union(&legs.each_ref()).unwrap();
        model.transform(Affine3A::from_rotation_y(13f32.to_radians()));
        let mut maker = maker(&model);
        let weak = make(&mut maker, &recipe());
        assert_eq!(states(&weak), [4, 0, 0], "{:?}", weak.standing);
        let is_thin = |figure: &Figure| {
            let mut findings = figure.report.findings.iter();
            findings.any(|finding| matches!(finding.kind, FindingKind::ThinLeg { .. }))
        };
        assert!(is_thin(&weak), "{:?}", weak.report);
        let repairs: Vec<Repair> =
            weak.report.findings.iter().filter_map(|finding| finding.suggestion?.repair()).collect();
        let cured = make(&mut maker, &Recipe { repairs, ..recipe() });
        assert!(!is_thin(&cured) && cured.report.passed, "{:?}", cured.report);
    }

    #[test]
    fn a_change_of_the_stand_closes_no_body_again() {
        let mut maker = maker(&animal([0.0; 4]));
        make(&mut maker, &recipe());
        let mut deeper = tipped(3.0, 2.0);
        (deeper.base.sink_mm, deeper.base.length_mm) = (2.0, Some(90.0));
        for recipe in [tipped(16.0, 0.0), deeper] {
            let steps = RefCell::new(Vec::new());
            let write_down = |step| {
                steps.borrow_mut().push(step);
                true
            };
            let before = maker.what_if(&self::recipe(), &recipe).unwrap().unwrap();
            let figure = maker.make(&recipe, &write_down).unwrap();
            assert_eq!(steps.take(), [Step::Base, Step::Check]);
            assert_eq!(recipe.in_photo(), self::recipe().in_photo());
            let after = maker.what_if(&self::recipe(), &recipe).unwrap().unwrap();
            assert_eq!((&after.standing, &after.stand), (&figure.standing, &figure.stand));
            // Asking first tells the same but for some hundredths of a mm.
            let [now, before] = [&figure.standing, &before.standing];
            let states =
                |standing: &crate::Standing| standing.feet.iter().map(|foot| foot.state).collect::<Vec<_>>();
            assert_eq!(states(now), states(before));
            for (now, before) in now.feet.iter().zip(&before.feet) {
                assert!(now.at.distance(before.at) < 0.1 && (now.gap - before.gap).abs() < 0.1);
            }
            let [now, before] = [now, before].map(|standing| standing.base.as_ref().unwrap());
            assert!((now.length - before.length).abs() < 0.1 && now.middle.distance(before.middle) < 0.1);
        }
        let trial = maker.what_if(&recipe(), &tipped(16.0, 0.0)).unwrap().unwrap();
        assert!(matches!(trial.findings[..], [FindingKind::FootHangs { .. }, ..]), "{:?}", trial.findings);
        // A maker that knows nothing yet says the same.
        let mut fresh = self::maker(&animal([0.0; 4]));
        let same = fresh.what_if(&recipe(), &tipped(16.0, 0.0)).unwrap().unwrap();
        assert_eq!((same.standing, same.findings), (trial.standing, trial.findings));
        // This needs another body.
        assert!(maker.what_if(&recipe(), &Recipe { height_mm: 30.0, ..recipe() }).is_none());
    }

    #[test]
    fn a_cut_is_parallel_to_the_base_and_holds_the_tip() {
        let mut maker = maker(&animal([0.0; 4]));
        let by_hand = make(&mut maker, &tipped(8.0, 0.0));
        let up = Some(by_hand.stand.up().to_array());
        let cut = Recipe { repairs: vec![Repair::CutFlat { height: 0.15, up }], ..recipe() };
        let figure = make(&mut maker, &cut);
        assert_eq!(states(&figure), [4, 0, 0], "{:?}", figure.standing);
        assert!(figure.stand.up().distance(by_hand.stand.up()) < 1e-4 && figure.stand.legs.is_empty());
        assert_eq!(figure.stand.height_mm, by_hand.stand.height_mm);
        // One from before, which counts from the floor of the raw model.
        let old = Recipe { repairs: vec![Repair::CutFlat { height: 0.15, up: None }], ..recipe() };
        let figure = make(&mut maker, &old);
        assert_eq!((figure.stand.tip, states(&figure)), (Default::default(), [4, 0, 0]));
        let height = figure.report.size.z - 3.0;
        assert!((height - 0.85 * HEIGHT).abs() < 0.5, "{height}");
    }
}
