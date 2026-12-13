//! Removes z-fighting from the town.
//!
//! The original map is full of surfaces that lie in exactly the same plane:
//! neighbouring ground chunks overlap by eight pixels and some models contain
//! two layers of road. GameMaker draws in a fixed order with a "less or equal"
//! depth test, so whatever is drawn last wins. A modern renderer sorts opaque
//! meshes freely, and those surfaces flicker. Here the draw order is baked into
//! the geometry: every later surface is lifted a hair above the earlier ones.

use bevy::math::{Vec2, Vec3};
use std::collections::HashMap;

/// Lift per layer. Far below anything visible, far above depth precision.
pub const LAYER_STEP: f32 = 0.008;
/// Surfaces closer than this count as lying in the same plane.
const SAME_PLANE: f32 = 0.05;
const MIN_OVERLAP_AREA: f32 = 1.0;
const CELL: f32 = 96.0;

pub struct Triangle {
    pub corners: [Vec3; 3],
    /// Which way the modeller meant the surface to face.
    pub facing: Vec3,
    /// Triangles of one model in one plane share a part and stay together.
    pub part: usize,
}

struct Plane {
    normal: Vec3,
    distance: f32,
    axis: usize,
    flat: [Vec2; 3],
}

impl Plane {
    fn new(triangle: &Triangle) -> Option<Self> {
        let [a, b, c] = triangle.corners;
        let mut normal = (b - a).cross(c - a).try_normalize()?;
        // The ground is only ever seen from above, whatever its normals say.
        if normal.y.abs() > 0.9 {
            normal *= normal.y.signum();
        } else if normal.dot(triangle.facing) < 0.0 {
            normal = -normal;
        }
        let size = normal.abs();
        let axis = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        let flat = triangle.corners.map(|corner| match axis {
            0 => Vec2::new(corner.y, corner.z),
            1 => Vec2::new(corner.x, corner.z),
            _ => Vec2::new(corner.x, corner.y),
        });
        Some(Self {
            normal,
            distance: normal.dot(a),
            axis,
            flat,
        })
    }

    /// The other plane, if it is the same one: whether it faces the same way.
    fn coincides(&self, other: &Plane) -> Option<bool> {
        let dot = self.normal.dot(other.normal);
        if self.axis != other.axis || dot.abs() < 0.9995 {
            return None;
        }
        ((self.distance - other.distance * dot.signum()).abs() < SAME_PLANE).then_some(dot > 0.0)
    }
}

fn signed_area(points: &[Vec2]) -> f32 {
    (0..points.len())
        .map(|i| points[i].perp_dot(points[(i + 1) % points.len()]))
        .sum::<f32>()
        * 0.5
}

/// Shared area of two triangles (Sutherland-Hodgman clipping).
fn overlap_area(a: &[Vec2; 3], b: &[Vec2; 3]) -> f32 {
    // Work near the origin; room coordinates would eat the precision.
    let origin = a[0];
    let mut clip = b.map(|point| point - origin);
    if signed_area(&clip) < 0.0 {
        clip.reverse();
    }
    let mut shape: Vec<Vec2> = a.iter().map(|point| *point - origin).collect();
    for edge in 0..3 {
        let (from, to) = (clip[edge], clip[(edge + 1) % 3]);
        let side = |point: Vec2| (to - from).perp_dot(point - from);
        let mut kept = Vec::with_capacity(shape.len() + 1);
        for i in 0..shape.len() {
            let (p, q) = (shape[i], shape[(i + 1) % shape.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                kept.push(p);
            }
            if sp * sq < 0.0 {
                kept.push(p.lerp(q, sp / (sp - sq)));
            }
        }
        if kept.len() < 3 {
            return 0.0;
        }
        shape = kept;
    }
    signed_area(&shape).abs()
}

fn cells(plane: &Plane) -> impl Iterator<Item = (usize, i32, i32)> {
    let low = plane.flat[0].min(plane.flat[1]).min(plane.flat[2]) / CELL;
    let high = plane.flat[0].max(plane.flat[1]).max(plane.flat[2]) / CELL;
    let axis = plane.axis;
    (low.x.floor() as i32..=high.x.floor() as i32).flat_map(move |u| {
        (low.y.floor() as i32..=high.y.floor() as i32).map(move |v| (axis, u, v))
    })
}

/// Lift coplanar triangles, given in draw order, so later ones stay on top.
/// Returns the number of layers the deepest stack needed.
pub fn separate(triangles: &mut [Triangle]) -> u32 {
    let planes: Vec<Option<Plane>> = triangles.iter().map(Plane::new).collect();

    // Sheets: coplanar triangles of one part, in order of first appearance.
    let mut sheet_ids: HashMap<(usize, [i32; 4]), usize> = HashMap::new();
    let mut sheets: Vec<Vec<usize>> = Vec::new();
    for (index, plane) in planes.iter().enumerate() {
        let Some(plane) = plane else { continue };
        let key = [
            (plane.normal.x * 50.0).round() as i32,
            (plane.normal.y * 50.0).round() as i32,
            (plane.normal.z * 50.0).round() as i32,
            (plane.distance * 4.0).round() as i32,
        ];
        let id = *sheet_ids
            .entry((triangles[index].part, key))
            .or_insert_with(|| {
                sheets.push(Vec::new());
                sheets.len() - 1
            });
        sheets[id].push(index);
    }

    let mut layer = vec![0u32; triangles.len()];
    let mut grid: HashMap<(usize, i32, i32), Vec<usize>> = HashMap::new();
    for sheet in &sheets {
        // Layers inside the sheet itself, then the height of what lies below.
        let mut base = 0;
        for (position, &index) in sheet.iter().enumerate() {
            let plane = planes[index].as_ref().unwrap();
            for &earlier in &sheet[..position] {
                let below = planes[earlier].as_ref().unwrap();
                if layer[earlier] >= layer[index]
                    && plane.coincides(below) == Some(true)
                    && overlap_area(&plane.flat, &below.flat) > MIN_OVERLAP_AREA
                {
                    layer[index] = layer[earlier] + 1;
                }
            }
            for cell in cells(plane) {
                for &earlier in grid.get(&cell).into_iter().flatten() {
                    let below = planes[earlier].as_ref().unwrap();
                    let Some(same_side) = plane.coincides(below) else {
                        continue;
                    };
                    // Back to back surfaces each move towards their own side.
                    let needed = if same_side { layer[earlier] + 1 } else { 1 };
                    if needed > base && overlap_area(&plane.flat, &below.flat) > MIN_OVERLAP_AREA {
                        base = needed;
                    }
                }
            }
        }
        for &index in sheet {
            layer[index] += base;
            for cell in cells(planes[index].as_ref().unwrap()) {
                grid.entry(cell).or_default().push(index);
            }
        }
    }

    for ((triangle, plane), layer) in triangles.iter_mut().zip(&planes).zip(&layer) {
        if let Some(plane) = plane {
            let lift = plane.normal * (*layer as f32 * LAYER_STEP);
            triangle.corners = triangle.corners.map(|corner| corner + lift);
        }
    }
    layer.into_iter().max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floor(part: usize, x: f32, size: f32) -> Triangle {
        Triangle {
            corners: [
                Vec3::new(x, 0.0, 0.0),
                Vec3::new(x + size, 0.0, 0.0),
                Vec3::new(x, 0.0, size),
            ],
            facing: Vec3::NEG_Y,
            part,
        }
    }

    #[test]
    fn later_ground_lies_above_earlier_ground() {
        let mut town = [
            floor(0, 8000.0, 100.0),
            floor(1, 8050.0, 100.0),
            floor(2, 8060.0, 100.0),
            floor(3, 9000.0, 100.0),
        ];
        assert_eq!(separate(&mut town), 2);
        let heights = town.map(|triangle| triangle.corners[0].y / LAYER_STEP);
        assert_eq!(heights, [0.0, 1.0, 2.0, 0.0]);
    }

    #[test]
    fn touching_neighbours_are_left_alone() {
        let mut town = [floor(0, 0.0, 100.0), floor(1, 100.0, 100.0)];
        assert_eq!(separate(&mut town), 0);
    }

    #[test]
    fn one_sheet_moves_as_a_whole() {
        // Both triangles of part 1 rise, though only one covers part 0.
        let mut town = [
            floor(0, 0.0, 50.0),
            floor(1, 10.0, 50.0),
            floor(1, 400.0, 50.0),
        ];
        separate(&mut town);
        assert_eq!(town[1].corners[0].y, LAYER_STEP);
        assert_eq!(town[2].corners[0].y, LAYER_STEP);
    }
}
