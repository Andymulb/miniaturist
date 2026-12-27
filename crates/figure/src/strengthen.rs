//! Tells where a body is thinner than wanted, so that a repair can add material there and nowhere else.

use std::sync::Arc;

use miniaturist_geometry::{
    Grid, Mesh,
    glam::{UVec3, Vec3},
    voxel::{Neighbors, blur, mark_inside, parts},
};
use rayon::prelude::*;

use crate::{
    cells::{both, grow, map, minus, relief, sticking_out},
    surface::REACH,
};

/// How strongly each repair of a list works at a place, from 0 to 1: fully where the body is too thin, then softly less,
/// and not at all elsewhere. None for repairs that work everywhere.
#[derive(Clone, Default)]
pub(crate) struct Strengths(pub Vec<Option<Arc<Grid<f32>>>>);

impl Strengths {
    /// The strength of the repair at this position of the list.
    pub fn at(&self, index: usize, place: Vec3) -> f32 {
        self.0.get(index).and_then(Option::as_ref).map_or(1.0, |strengths| between(strengths, place))
    }
}

/// The strengths for what is thinner than `below` mm on a figure, in the cells of the body that it was made from. `unit` is
/// the length of 1 in mm.
pub(crate) fn thin_places(figure: &Mesh, body: &Grid<bool>, below: f32, unit: f32) -> Grid<f32> {
    let mut cells = map(body, |_| false);
    mark_inside(figure, &mut cells);
    // Where the raw model is a single sheet, both sides of the surface were pulled onto it, and nothing is left inside. The
    // body still has its cells there, farther away from the figure than the pull reaches.
    let flat = minus(body, &grow(&cells, REACH));
    cells.cells.par_iter_mut().zip(&flat.cells).for_each(|(cell, &flat)| *cell |= flat);
    let in_mm = Grid { pitch: cells.pitch * unit, ..cells };
    body.with_cells(thin_in_cells(&in_mm, below).cells)
}

/// The same for a body in cells whose places are in mm. Thin is what the print check calls too thin.
pub(crate) fn thin_in_cells(body: &Grid<bool>, below: f32) -> Grid<f32> {
    /// Volume in mm³ of the smallest thin part that counts. Crumbs would leave little lumps.
    const CRUMB: f32 = 0.12;
    /// How far around thin places the full strength reaches, and how softly it ends, as parts of the wanted thickness. The
    /// check leaves out the last bit of a thin part where it joins the body. It breaks there first, so this has to cover it.
    const SKIRT: f32 = 2.0;
    const SOFT: f32 = 0.8;
    let thin = parts(&sticking_out(body, below, relief(below)), Neighbors::All);
    let is_large =
        |&part: &u32| part > 0 && thin.sizes[part as usize - 1] as f32 * body.pitch.powi(3) >= CRUMB;
    let thin = body.with_cells(thin.labels.cells.par_iter().map(is_large).collect());
    let thin = both(&grow(&thin, SKIRT * below / body.pitch), body);
    // The share of thin places among all places of the body nearby. So it doesn't fade with the distance to the body.
    let nearby = |set| blur(&map(set, |cell| f32::from(u8::from(cell))), SOFT * below / body.pitch);
    let (thin, all) = (nearby(&thin), nearby(body));
    let share = |(&thin, &all): (&f32, &f32)| if thin > 0.0 { (thin / all).min(1.0) } else { 0.0 };
    body.with_cells(thin.cells.par_iter().zip(&all.cells).map(share).collect())
}

/// The value at a place between the middles of the cells. 0 outside of the grid.
pub(crate) fn between(values: &Grid<f32>, place: Vec3) -> f32 {
    let from_first = (place - values.origin) / values.pitch - 0.5;
    let low = from_first.floor();
    if low.cmplt(Vec3::ZERO).any() || (low + 1.0).cmpge(values.size.as_vec3()).any() {
        return 0.0;
    }
    let far = from_first - low;
    let corners = (0..8).map(|i| UVec3::new(i & 1, i >> 1 & 1, i >> 2));
    let part = |corner: UVec3| {
        let side = corner.as_vec3();
        let weight = (side * far + (1.0 - side) * (1.0 - far)).element_product();
        weight * values.cells[values.index(low.as_uvec3() + corner)]
    };
    corners.map(part).sum()
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{
        glam::{Vec2, vec3},
        solid::{hull, union},
    };

    use super::*;
    use crate::{
        Cure, Figure, Finding, FindingKind, Maker, Recipe, Repair, Spot,
        shapes::{ball, block, raw, rod},
    };

    const HEIGHT: f32 = 44.0;

    fn recipe(repairs: Vec<Repair>) -> Recipe {
        Recipe { height_mm: HEIGHT, repairs, ..Recipe::default() }
    }

    fn make(maker: &mut Maker, repairs: &[Repair]) -> Figure {
        maker.make(&recipe(repairs.to_vec()), &|_| true).unwrap()
    }

    fn maker(parts: &[Mesh]) -> Maker {
        Maker::new(Arc::new(raw(&union(&parts.iter().collect::<Vec<_>>()).unwrap())))
    }

    fn thin_parts(figure: &Figure) -> Vec<&Finding> {
        let is_thin = |finding: &&Finding| matches!(finding.kind, FindingKind::ThinPart { .. });
        figure.report.findings.iter().filter(is_thin).collect()
    }

    fn suggested(figure: &Figure) -> Vec<Repair> {
        figure.report.findings.iter().filter_map(|it| it.suggestion.and_then(Cure::repair)).collect()
    }

    /// The farthest that anything between two heights above the base has moved outwards or inwards.
    fn moved(before: &Figure, after: &Figure, is_meant: impl Fn(Vec3) -> bool) -> f32 {
        let places = after.finished.positions.iter().filter(|p| is_meant(**p - Vec3::Z * after.base_top));
        places.map(|p| before.finished.nearest(*p).unwrap().distance(*p)).fold(0.0, f32::max)
    }

    /// How thick an ear is from front to back at a place in its middle, in mm above the base.
    fn thickness(figure: &Figure, place: Vec3) -> f32 {
        const STEP: f32 = 0.02;
        let first = place + vec3(0.0, -3.0, figure.base_top);
        let mut line = Grid::filled(UVec3::new(1, 300, 1), first, STEP, false);
        mark_inside(&figure.finished, &mut line);
        line.count() as f32 * STEP
    }

    /// A thick body and a thick head with an ear 0.6 mm thick. An eye stands out 0.6 mm close to it.
    fn head() -> [Mesh; 4] {
        [
            block(vec3(-15.0, -8.0, 0.0), vec3(10.0, 8.0, 20.0)),
            block(vec3(0.0, -8.0, 19.0), vec3(16.0, 8.0, 36.0)),
            block(vec3(2.0, -5.3, 35.0), vec3(9.0, -4.7, 44.0)),
            ball(vec3(5.0, -7.4, 32.0), 1.2),
        ]
    }

    #[test]
    fn only_the_thin_part_gets_thicker() {
        let mut maker = maker(&head());
        let before = make(&mut maker, &[]);
        assert_eq!(thin_parts(&before).len(), 1, "{:?}", before.report);
        let repairs = suggested(&before);
        assert!(matches!(repairs[..], [Repair::Thicken { below_mm: Some(1.2), .. }]), "{repairs:?}");
        let after = make(&mut maker, &repairs);
        assert!(after.report.findings.is_empty(), "{:?}", after.report);
        assert_eq!(before.subject, after.subject);
        // The ear begins 1.5 mm below the top of the head in effect.
        let below = moved(&before, &after, |p| (10.0..33.0).contains(&p.z));
        assert!(below < 0.02, "{below}");
        let ear = thickness(&after, vec3(5.5, -5.0, 39.5));
        assert!((1.15..1.7).contains(&ear), "{ear}");
    }

    #[test]
    fn a_thin_part_also_gets_thicker_where_it_joins_the_body() {
        // The check doesn't call the last millimetre thin.
        let mut maker = maker(&[
            block(vec3(-15.0, -8.0, 0.0), vec3(15.0, 8.0, 34.0)),
            block(vec3(-6.0, -0.2, 33.0), vec3(6.0, 0.2, 44.0)),
        ]);
        let before = make(&mut maker, &[]);
        let after = make(&mut maker, &suggested(&before));
        let grown = |z| [&after, &before].map(|it| thickness(it, vec3(0.0, 0.0, z)));
        let [root, middle] = [34.1, 39.0].map(grown).map(|[after, before]| after - before);
        assert!(middle > 0.7 && root > 0.8 * middle, "{root} and {middle}");
    }

    #[test]
    fn a_single_sheet_gets_thicker_too() {
        // Close above the base, where feet get a little stronger. So the check sees it, but the body has no thickness there.
        let body = raw(&block(vec3(-15.0, -8.0, 0.0), vec3(15.0, 8.0, HEIGHT)));
        let corners =
            [vec3(14.0, -4.0, 3.0), vec3(22.0, -4.0, 3.0), vec3(22.0, 4.0, 3.0), vec3(14.0, 4.0, 3.0)];
        let mut model = body.clone();
        model.append(&Mesh::new(corners.to_vec(), vec![[0, 1, 2], [0, 2, 3]]));
        let mut maker = Maker::new(Arc::new(model));
        let before = make(&mut maker, &[]);
        assert_eq!(thin_parts(&before).len(), 1, "{:?}", before.report);
        let after = make(&mut maker, &suggested(&before));
        assert!(thin_parts(&after).is_empty(), "{:?}", after.report);
    }

    #[test]
    fn a_thin_blade_close_to_a_wall_leaves_no_lump_on_it() {
        // A wedge with a sharp tip, 0.8 mm beside a thick wall. It needs two rounds.
        let [x, back, front] = [7.0, -0.8, -1.4];
        let foot = [vec3(-x, front, 9.0), vec3(x, front, 9.0), vec3(-x, back, 9.0), vec3(x, back, 9.0)];
        let wedge = hull(&[&foot[..], &[vec3(0.0, (back + front) / 2.0, 42.0)]].concat()).unwrap();
        let mut maker = maker(&[
            block(vec3(-18.0, 0.0, 0.0), vec3(18.0, 12.0, 44.0)),
            block(vec3(-18.0, -12.0, 0.0), vec3(18.0, 1.0, 12.0)),
            wedge,
        ]);
        let before = make(&mut maker, &[]);
        let mut in_rounds = |as_wanted: fn(Repair) -> Repair| {
            let (mut repairs, mut figure, mut rounds) = (Vec::new(), before.clone(), 0);
            while !thin_parts(&figure).is_empty() && rounds < 3 {
                repairs.extend(suggested(&figure).into_iter().map(as_wanted));
                (figure, rounds) = (make(&mut maker, &repairs), rounds + 1);
            }
            (figure, rounds)
        };
        let (after, rounds) = in_rounds(|repair| repair);
        assert_eq!((rounds, thin_parts(&after).len()), (2, 0), "{:?}", after.report);
        let (with_balls, _) = in_rounds(|repair| match repair {
            Repair::Thicken { at, radius, by_mm, .. } => {
                Repair::Thicken { at, radius, by_mm, below_mm: None }
            }
            other => other,
        });
        let wall = |after| moved(&before, after, |p| p.y > back / 5.0 && p.z > 14.0);
        let [new, old] = [&after, &with_balls].map(wall);
        assert!(new <= old + 0.01, "{new} instead of {old}");
    }

    #[test]
    fn nothing_changes_where_nothing_is_thin() {
        let mut maker = maker(&head());
        let ear = Spot { x: 0.0, y: -0.11, z: 0.95 };
        let (body, radius) = (Spot { x: -0.2, y: -0.18, z: 0.2 }, 0.1);
        let older = [
            Repair::Thicken { at: ear, radius: 0.2, by_mm: 0.7, below_mm: None },
            Repair::Smooth { at: body, radius, strength: 0.5 },
            Repair::CloseHole { at: body, radius },
            Repair::Remove { at: ear },
        ];
        let strengthen = Repair::Thicken { at: body, radius, by_mm: 1.0, below_mm: Some(1.2) };
        let plain = make(&mut maker, &older);
        for place in [0, 2, 4] {
            let mut repairs = older.to_vec();
            repairs.insert(place, strengthen);
            let same = make(&mut maker, &repairs);
            assert!(same.finished == plain.finished && same.subject == plain.subject, "{place}");
        }
    }

    #[test]
    fn a_recipe_can_name_two_thicknesses_and_lose_a_part_between_them() {
        // Two ears, 0.6 and 1.6 mm thick, and a spike between them.
        let mut maker = maker(&[
            block(vec3(-15.0, -8.0, 0.0), vec3(15.0, 8.0, 30.0)),
            block(vec3(-13.0, -0.3, 29.0), vec3(-6.0, 0.3, 40.0)),
            block(vec3(6.0, -0.8, 29.0), vec3(13.0, 0.8, 40.0)),
            rod(Vec2::ZERO, [29.0, 44.0], 0.7),
        ]);
        let spot = |x: f32, z: f32| Spot { x: x / HEIGHT, y: 0.0, z: z / HEIGHT };
        let strengthen =
            |x, below| Repair::Thicken { at: spot(x, 36.0), radius: 0.4, by_mm: 0.5, below_mm: Some(below) };
        let remove = Repair::Remove { at: spot(0.0, 40.0) };
        let ears = |figure: &Figure| [-9.5, 9.5].map(|x| thickness(figure, vec3(x, 0.0, 35.0)));
        let before = ears(&make(&mut maker, &[]));
        assert!(before[0] < 0.7 && before[1] > 1.5, "{before:?}");
        let grown = |figure: &Figure| {
            let after = ears(figure);
            [after[0] - before[0], after[1] - before[1]]
        };
        let is_near = |grown: [f32; 2], wanted: [f32; 2]| {
            grown.iter().zip(wanted).all(|(grown, wanted)| (grown - wanted).abs() < 0.15)
        };
        let one = make(&mut maker, &[strengthen(-9.5, 1.2), strengthen(9.5, 1.2)]);
        assert!(is_near(grown(&one), [1.0, 0.0]), "{:?}", grown(&one));
        let both = make(&mut maker, &[strengthen(-9.5, 1.2), remove, strengthen(9.5, 2.0)]);
        assert!(is_near(grown(&both), [1.0, 1.0]), "{:?}", grown(&both));
        let top = |figure: &Figure| figure.finished.bounds().unwrap().max.z - figure.base_top;
        assert!(top(&one) > 42.0 && top(&both) < 41.0, "{} and {}", top(&one), top(&both));
        // A photo shows no spike either, but both ears as they were.
        let only_removed = make(&mut maker, &[remove]);
        assert_eq!(both.subject, only_removed.subject);
    }

    #[test]
    fn whoever_thickens_a_place_by_hand_gets_that_much_on_top() {
        let mut maker = maker(&head());
        let repairs = suggested(&make(&mut maker, &[]));
        let strong = make(&mut maker, &repairs);
        let top = Vec3::Z * strong.base_top;
        // On the ear and in the middle of the head's front, both inside the ball of the repair.
        for place in [vec3(3.0, -6.0, 40.0), vec3(9.0, -8.0, 34.0)] {
            let on_surface =
                strong.finished.nearest(strong.stand.place(Spot::from_mm(place, HEIGHT))).unwrap();
            let at = strong.stand.spot(strong.nearest(on_surface));
            let there = strong.added_at(&recipe(repairs.clone()), at);
            let by_hand = Repair::Thicken { at, radius: 0.08, by_mm: there + 0.4, below_mm: None };
            let thicker = make(&mut maker, &[&repairs[..], &[by_hand]].concat());
            let is_close = |p: Vec3| p.distance(on_surface - top) < 2.0;
            let more = moved(&strong, &thicker, is_close);
            assert!((more - 0.4).abs() < 0.2, "{more} at {on_surface}, where there was {there}");
        }
    }

    #[test]
    fn older_recipes_stay_as_they_are() {
        let old = r#"{"action":"thicken","at":{"x":0.5,"y":0.0,"z":0.25},"radius":0.125,"by_mm":0.5}"#;
        let repair: Repair = serde_json::from_str(old).unwrap();
        assert!(matches!(repair, Repair::Thicken { below_mm: None, .. }));
        assert_eq!(serde_json::to_string(&repair).unwrap(), old);
    }
}
