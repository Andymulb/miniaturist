//! What carries the figure: its legs, followed from the base upwards.

use std::{collections::BTreeMap, f32::consts::PI};

use miniaturist_geometry::{
    Bounds, Grid,
    glam::{UVec3, Vec3},
    voxel::parts_in_layers,
};
use rayon::prelude::*;

use super::{Finding, FindingKind, Severity, cure::Trial};
use crate::{Limits, repair::Area};

/// A stretch of a leg that stands alone: nothing branches off and nothing joins it.
pub(super) struct Leg {
    /// One per layer.
    sections: Vec<Section>,
}

/// A cross-section.
#[derive(Clone, Copy)]
struct Section {
    middle: Vec3,
    /// Middle of one of its cells.
    inside: Vec3,
    /// Diameter in mm of a circle with the same area.
    diameter: f32,
}

/// A connected part of a layer.
#[derive(Default)]
struct Part {
    cells: usize,
    /// Sum of the places of its cells.
    sum: Vec3,
    /// Place of the last of them.
    last: Vec3,
    /// Numbers of the parts right below.
    below: Vec<u32>,
}

impl Leg {
    /// Diameter in mm at the thinnest place, and that place.
    pub fn thinnest(&self) -> (f32, Vec3) {
        let Section { diameter, middle, .. } = self.thinnest_section();
        (diameter, middle)
    }

    /// Diameter in mm that half of it stays below.
    fn usual_diameter(&self) -> f32 {
        let mut diameters: Vec<f32> = self.sections.iter().map(|section| section.diameter).collect();
        diameters.sort_unstable_by(f32::total_cmp);
        diameters[diameters.len() / 2]
    }

    fn thinnest_section(&self) -> Section {
        *self.sections.iter().min_by(|a, b| a.diameter.total_cmp(&b.diameter)).expect("a leg has sections")
    }

    /// Tells if the leg is thinner than the print method needs.
    pub fn finding(&self, trial: &Trial, limits: &Limits) -> Option<Finding> {
        let thinnest = self.thinnest_section();
        if thinnest.diameter >= limits.leg {
            return None;
        }
        let thin: Vec<&Section> =
            self.sections.iter().filter(|section| section.diameter < limits.leg).collect();
        let places: Vec<Vec3> = thin.iter().map(|section| section.middle).collect();
        let bounds = Bounds::of(&places).expect("the thinnest place is thin");
        // What has to be added on each side in all. With less than half a cell more, nothing might happen.
        let needed = |section: &Section| {
            (trial.already)(section.middle) + (limits.leg - section.diameter + trial.cells.pitch) / 2.0
        };
        let least = thin.iter().map(|section| needed(section)).fold(0.0, f32::max);
        let area = |amount: f32| {
            // The smallest one in which every thin place gets what it needs.
            let mut area = Area { center: thinnest.middle, radius: limits.leg };
            while thin.iter().any(|section| area.strength(section.middle) * amount < needed(section)) {
                area.radius *= 1.1;
            }
            area
        };
        let is_cured = |cells: &Grid<bool>| {
            let parts = parts_in_layers(cells);
            let size = |place| parts.labels.cells[cells.index(cells.cell_at(place)?)].checked_sub(1);
            thin.iter().all(|section| {
                size(section.inside)
                    .is_some_and(|part| diameter(parts.sizes[part as usize], cells.pitch) >= limits.leg)
            })
        };
        Some(Finding {
            kind: FindingKind::ThinLeg {
                diameter: thinnest.diameter,
                wanted: limits.leg,
                height: thinnest.middle.z - trial.base_top,
            },
            severity: if thinnest.diameter < limits.wall { Severity::Fails } else { Severity::Warning },
            at: thinnest.middle,
            suggestion: trial.thicken(bounds, least, area, is_cured),
        })
    }
}

/// Diameter in mm of a circle that is as large as some cells.
fn diameter(cells: usize, pitch: f32) -> f32 {
    2.0 * pitch * (cells as f32 / PI).sqrt()
}

/// Finds the legs of a figure in a box, from some height on, in mm. A leg must be at least `least` mm thick.
///
/// Wherever columns join or split, a new stretch begins. Bumps under the belly have nothing below them and tufts of fur
/// nothing on top, so neither is taken for a leg. Nor are strands and handles, which leave a column that goes on much
/// thicker beside them.
pub(super) fn legs(cells: &Grid<bool>, bottom: f32, room: Bounds, least: f32) -> Vec<Leg> {
    /// Legs end below this part of the figure's height.
    const HIGHEST: f32 = 0.4;
    /// Length of the shortest leg, as part of the figure's height.
    const SHORTEST: f32 = 0.04;
    /// What is thicker than this part of the figure's width is a trunk, such as the body of a sitting figure.
    const TRUNK: f32 = 0.4;
    /// A column begins with a cross-section larger than this, in mm². Once it stands, it may get thinner.
    const SMALLEST: f32 = 0.3;
    let size = room.size();
    let (layers, sizes) = layers(cells, bottom, room.min.z + HIGHEST * size.z);
    let count = |number: u32| sizes[number as usize - 1];
    // Beside something five times as large, a cross-section neither joins nor splits a column.
    let is_speck = |cells: usize, beside: usize| 5 * cells <= beside;
    let mut legs = Vec::new();
    // What stands on the base in the layer below, by the number of the cross-section.
    let mut standing = BTreeMap::<u32, Leg>::new();
    for (z, layer) in layers.iter().enumerate() {
        // The cross-sections of this layer that stand on the base, each with what it stands on.
        let held: Vec<(u32, &Part, Vec<u32>)> = layer
            .iter()
            .filter(|(_, part)| z > 0 || part.cells as f32 * cells.pitch * cells.pitch > SMALLEST)
            .map(|(&number, part)| {
                let below = part.below.iter().copied().filter(|number| standing.contains_key(number));
                let largest = below.clone().map(count).max().unwrap_or(0);
                (number, part, below.filter(|&number| !is_speck(count(number), largest)).collect())
            })
            .filter(|(_, _, below): &(_, _, Vec<u32>)| z == 0 || !below.is_empty())
            .collect();
        let mut next = BTreeMap::new();
        for (number, part, below) in &held {
            // The largest one beside it that stands on the same.
            let stands_on_the_same = |other: &Part| other.below.iter().any(|number| below.contains(number));
            let others = held.iter().filter(|(other, part, _)| other != number && stands_on_the_same(part));
            let beside = others.map(|(_, part, _)| part.cells).max().unwrap_or(0);
            // A strand of fur or a handle that leaves a column.
            if is_speck(part.cells, beside) {
                continue;
            }
            let leg = match below[..] {
                [on] if is_speck(beside, part.cells) => standing.remove(&on),
                _ => None,
            };
            let mut leg = leg.unwrap_or(Leg { sections: Vec::new() });
            leg.sections.push(Section {
                middle: part.sum / part.cells as f32,
                inside: part.last,
                diameter: diameter(part.cells, cells.pitch),
            });
            next.insert(*number, leg);
        }
        let ended = std::mem::replace(&mut standing, next).into_iter();
        let goes_on = |number: u32| layer.values().any(|part| part.below.contains(&number));
        legs.extend(ended.filter(|&(number, _)| goes_on(number)).map(|(_, leg)| leg));
    }
    legs.extend(standing.into_values());
    legs.retain(|leg| {
        let is_long = leg.sections.len() as f32 * cells.pitch >= SHORTEST * size.z;
        // However thick the rest of it is: what carries the figure on less than a leg needs is a leg.
        let is_trunk = leg.usual_diameter() >= TRUNK * size.x.min(size.y) && leg.thinnest().0 >= least;
        is_long && !is_trunk
    });
    legs
}

/// The connected parts of the layers between two heights by their numbers, and the number of cells of each.
fn layers(cells: &Grid<bool>, bottom: f32, top: f32) -> (Vec<BTreeMap<u32, Part>>, Vec<usize>) {
    let layer = cells.layer_len();
    let at =
        |z: f32| (((z - cells.origin.z) / cells.pitch).round().max(0.0) as usize).min(cells.size.z as usize);
    let (from, to) = (at(bottom), at(top).max(at(bottom)));
    let slice = Grid {
        size: UVec3::new(cells.size.x, cells.size.y, (to - from) as u32),
        origin: cells.origin + Vec3::Z * from as f32 * cells.pitch,
        pitch: cells.pitch,
        cells: cells.cells[from * layer..to * layer].to_vec(),
    };
    let parts = parts_in_layers(&slice);
    let labels = &parts.labels.cells;
    let found = (0..to - from).into_par_iter().map(|z| {
        let mut found = BTreeMap::<u32, Part>::new();
        for i in (z * layer..(z + 1) * layer).filter(|&i| labels[i] > 0) {
            let part = found.entry(labels[i]).or_default();
            part.cells += 1;
            part.last = slice.center_at(i);
            part.sum += part.last;
            let below = if z > 0 { labels[i - layer] } else { 0 };
            if below > 0 && !part.below.contains(&below) {
                part.below.push(below);
            }
        }
        found
    });
    (found.collect(), parts.sizes)
}
