//! Squarified treemap layout (Bruls, Huizing and van Wijk, 2000): rows of
//! rectangles as close to square as the sizes allow. Pure arithmetic, so
//! the real scan in Phase 7 can use it unchanged.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Lays out `sizes`, largest first, in a box `width` by `height`. The
/// result is in fractions of the box, one area for each size.
pub fn layout(sizes: &[u64], width: f32, height: f32) -> Vec<Area> {
    let total: u64 = sizes.iter().sum();
    if total == 0 || width <= 0.0 || height <= 0.0 {
        return vec![
            Area {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0
            };
            sizes.len()
        ];
    }
    let scale = f64::from(width) * f64::from(height) / total as f64;
    let areas: Vec<f32> = sizes.iter().map(|&s| (s as f64 * scale) as f32).collect();
    let mut left = Area {
        x: 0.0,
        y: 0.0,
        w: width,
        h: height,
    };
    let mut result = Vec::with_capacity(sizes.len());
    let mut start = 0;
    while start < areas.len() {
        let side = left.w.min(left.h);
        let mut end = start + 1;
        // Grow the row for as long as its worst shape gets better.
        while end < areas.len()
            && worst(&areas[start..=end], side) <= worst(&areas[start..end], side)
        {
            end += 1;
        }
        place_row(&areas[start..end], &mut left, &mut result);
        start = end;
    }
    for area in &mut result {
        area.x /= width;
        area.w /= width;
        area.y /= height;
        area.h /= height;
    }
    result
}

/// The most stretched shape in a row along `side`; 1 is a square.
fn worst(row: &[f32], side: f32) -> f32 {
    let sum: f32 = row.iter().sum();
    let thick = sum / side.max(f32::EPSILON);
    row.iter()
        .map(|area| {
            let long = area / thick.max(f32::EPSILON);
            (long / thick).max(thick / long.max(f32::EPSILON))
        })
        .fold(0.0, f32::max)
}

fn place_row(row: &[f32], left: &mut Area, result: &mut Vec<Area>) {
    let sum: f32 = row.iter().sum();
    let upright = left.w >= left.h;
    let side = if upright { left.h } else { left.w };
    let thick = sum / side.max(f32::EPSILON);
    let mut along = 0.0;
    for area in row {
        let long = area / thick.max(f32::EPSILON);
        result.push(if upright {
            Area {
                x: left.x,
                y: left.y + along,
                w: thick,
                h: long,
            }
        } else {
            Area {
                x: left.x + along,
                y: left.y,
                w: long,
                h: thick,
            }
        });
        along += long;
    }
    if upright {
        left.x += thick;
        left.w -= thick;
    } else {
        left.y += thick;
        left.h -= thick;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_fill_the_box_and_match_their_sizes() {
        let sizes = [600, 300, 200, 100, 60, 40, 20];
        let total: u64 = sizes.iter().sum();
        let areas = layout(&sizes, 900.0, 240.0);
        for (size, area) in sizes.iter().zip(&areas) {
            let share = *size as f32 / total as f32;
            assert!((area.w * area.h - share).abs() < 0.001);
            assert!(area.x >= -0.001 && area.x + area.w <= 1.001);
            assert!(area.y >= -0.001 && area.y + area.h <= 1.001);
        }
    }

    #[test]
    fn nothing_to_show_is_not_an_error() {
        assert!(layout(&[], 100.0, 100.0).is_empty());
        assert_eq!(layout(&[0, 0], 100.0, 100.0).len(), 2);
        assert_eq!(layout(&[5], 0.0, 0.0).len(), 1);
    }
}
