//! Mission Control geometry. All coordinates are physical pixels in the host
//! window. Keep tracker order stable so that arrow navigation and clicks agree.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x
            && y >= self.y
            && x < self.x.saturating_add(self.w)
            && y < self.y.saturating_add(self.h)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tile {
    pub image: Rect,
    pub caption: Rect,
}

#[derive(Clone, Copy)]
struct Spacing {
    column: i32,
    row: i32,
    caption: i32,
}

impl Spacing {
    fn new(scale: f32) -> Self {
        let scale = if scale.is_finite() && scale > 0. {
            scale.clamp(0.5, 5.)
        } else {
            1.
        };
        let pixels = |dip: f32| (dip * scale).round() as i32;
        Self {
            column: pixels(22.),
            row: pixels(18.),
            caption: pixels(32.),
        }
    }
}

fn aspect(&(w, h): &(i32, i32)) -> f64 {
    if w > 0 && h > 0 {
        f64::from(w) / f64::from(h)
    } else {
        16. / 9.
    }
}

// Keep room for portrait captions. Conversely, a long toolbar should not
// consume a whole row. The image itself is always fitted at its real ratio.
fn weight(ratio: f64) -> f64 {
    ratio.clamp(0.80, 3.2)
}

struct Row<'a> {
    ratios: &'a [f64],
    height: i32,
    limit: i32,
}

struct Plan<'a> {
    rows: Vec<Row<'a>>,
    score: f64,
}

// Aim for the same preview height across rows, so split by summed aspect
// ratio rather than by number of windows. Prefer a fuller first row on ties.
fn cut(ratios: &[f64], remaining: usize) -> usize {
    if remaining == 1 {
        return ratios.len();
    }
    let target = ratios.iter().copied().map(weight).sum::<f64>() / remaining as f64;
    let mut sum = 0.;
    let limit = ratios.len() - remaining + 1;
    for (i, &aspect) in ratios[..limit].iter().enumerate() {
        let w = weight(aspect);
        if i > 0 && sum + w * 0.5 > target + 1e-8 {
            return i;
        }
        sum += w;
    }
    limit
}

fn plan(mut ratios: &[f64], area: Rect, gap: Spacing, count: usize) -> Option<Plan<'_>> {
    let count_i = i32::try_from(count).ok()?;
    let overhead = (gap.caption + gap.row).checked_mul(count_i)? - gap.row;
    let available = area.h - overhead;
    if available < count_i {
        return None;
    }
    let base = available / count_i;
    let mut spare = available;
    let mut rows = Vec::with_capacity(count);
    for remaining in (1..=count).rev() {
        let (row, rest) = ratios.split_at(cut(ratios, remaining));
        let columns = i32::try_from(row.len()).ok()?;
        let width = area.w - gap.column.checked_mul(columns - 1)?;
        if width < columns {
            return None;
        }
        let units = row.iter().copied().map(weight).sum::<f64>();
        let limit = (f64::from(width) / units).floor() as i32;
        if limit < 1 {
            return None;
        }
        let height = base.min(limit);
        spare -= height;
        rows.push(Row {
            ratios: row,
            height,
            limit,
        });
        ratios = rest;
    }
    // A row that already fills the width leaves vertical space for shorter
    // rows. Cap the boost so a final lone tile doesn't dominate the display.
    let flexible = rows.iter().filter(|r| r.height < r.limit).count().max(1) as i32;
    let boost = (spare / flexible).min(base / 5);
    for row in &mut rows {
        row.height = (row.height + boost).min(row.limit);
    }
    // Geometric mean preview scale, weighted per window. In particular a
    // single enormous thumbnail has diminishing returns compared to many
    // readable ones.
    let score = rows
        .iter()
        .map(|r| f64::from(r.height).ln() * r.ratios.len() as f64)
        .sum();
    Some(Plan { rows, score })
}

fn fit(slot: Rect, ratio: f64, caption: i32) -> Tile {
    let w = ((f64::from(slot.h) * ratio).round() as i32).clamp(1, slot.w);
    let h = ((f64::from(slot.w) / ratio).round() as i32).clamp(1, slot.h);
    let image = Rect {
        x: slot.x + (slot.w - w) / 2,
        y: slot.y + (slot.h - h) / 2,
        w,
        h,
    };
    Tile {
        image,
        caption: Rect {
            y: image.y + image.h,
            h: caption,
            ..slot
        },
    }
}

fn render(plan: Plan<'_>, area: Rect, gap: Spacing) -> Vec<Tile> {
    let mut result = Vec::new();
    let used = plan
        .rows
        .iter()
        .map(|r| r.height + gap.caption)
        .sum::<i32>()
        + (plan.rows.len() as i32 - 1) * gap.row;
    // Round row offsets up and offsets within each slot down (in fit).
    // This keeps the final image centered even when both spans are odd.
    let mut y = area.y + (area.h - used + 1) / 2;
    for row in plan.rows {
        let slot_width =
            |ratio: f64| ((f64::from(row.height) * weight(ratio)).floor() as i32).max(1);
        let width = row.ratios.iter().copied().map(slot_width).sum::<i32>()
            + (row.ratios.len() as i32 - 1) * gap.column;
        let mut x = area.x + (area.w - width + 1) / 2;
        for &ratio in row.ratios {
            let slot = Rect {
                x,
                y,
                w: slot_width(ratio),
                h: row.height,
            };
            result.push(fit(slot, ratio, gap.caption));
            x = x.saturating_add(slot.w).saturating_add(gap.column);
        }
        y = y
            .saturating_add(row.height + gap.caption)
            .saturating_add(gap.row);
    }
    result
}

pub(super) fn arrange(area: Rect, sizes: &[(i32, i32)], scale: f32) -> Vec<Tile> {
    if area.w <= 0
        || area.h <= 0
        || area.x.checked_add(area.w).is_none()
        || area.y.checked_add(area.h).is_none()
    {
        return Vec::new();
    }
    let gap = Spacing::new(scale);
    let area = if sizes.len() == 1 {
        // A single window retains a 13% margin on all four sides.
        let x = (f64::from(area.w) * 0.13).round() as i32;
        let y = (f64::from(area.h) * 0.13).round() as i32;
        Rect {
            x: area.x + x,
            y: area.y + y,
            w: area.w - 2 * x,
            h: area.h - 2 * y,
        }
    } else {
        area
    };
    let ratios: Vec<_> = sizes.iter().map(aspect).collect();
    (1..=sizes.len())
        .filter_map(|rows| plan(&ratios, area, gap, rows))
        .max_by(|a, b| a.score.total_cmp(&b.score))
        .map_or_else(Vec::new, |best| render(best, area, gap))
}

/// The nearest cell in the same row for horizontal keys, or the nearest
/// horizontal center in the next row for vertical keys. No wrap at edges.
pub(super) fn neighbor(tiles: &[Tile], from: usize, dx: i32, dy: i32) -> usize {
    let Some(origin) = tiles.get(from) else {
        return tiles.len().saturating_sub(1);
    };
    let center = |r: Rect| {
        (
            2 * i64::from(r.x) + i64::from(r.w),
            2 * i64::from(r.y) + i64::from(r.h),
        )
    };
    let (x, y) = center(origin.image);
    tiles
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let (cx, cy) = center(t.image);
            // Fitting ultrawide windows can round the center by half a pixel.
            let row = (cy - y).abs();
            let col = (cx - x).abs();
            if dy != 0 && row > 1 && (cy - y).signum() == i64::from(dy.signum()) {
                Some((row, col, i))
            } else if dx != 0 && row <= 1 && (cx - x).signum() == i64::from(dx.signum()) {
                Some((0, col, i))
            } else {
                None
            }
        })
        .min_by(|a, b| {
            if a.0.abs_diff(b.0) <= 1 {
                a.1.cmp(&b.1)
            } else {
                a.0.cmp(&b.0)
            }
        })
        .map_or(from, |(_, _, i)| i)
}

#[cfg(test)]
mod tests;
