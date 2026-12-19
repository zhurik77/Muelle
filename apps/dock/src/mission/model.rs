use super::layout::Rect;
#[derive(Default)]
pub(super) struct Selection {
    pub page: usize,
    pub index: usize,
}

impl Selection {
    pub fn jump(&mut self, n: usize, len: usize, capacity: usize) {
        let n = n.min(len.saturating_sub(1));
        self.page = n / capacity;
        self.index = n % capacity;
    }
    pub fn step(&mut self, delta: isize, len: usize, capacity: usize) {
        let pos = self.page * capacity + self.index;
        self.jump(
            (pos as isize + delta).rem_euclid(len.max(1) as isize) as usize,
            len,
            capacity,
        );
    }
}

pub(super) fn matches_query(title: &str, app: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let text = format!("{app} {title}").to_lowercase();
    query
        .split_whitespace()
        .all(|word| text.contains(&word.to_lowercase()))
}

pub(super) struct View {
    pub area: Rect,
    pub footer: Rect,
    pub desks: Vec<(usize, Rect)>,
    pub add: Rect,
    pub capacity: usize,
    pub task: Rect,
    pub filter: Rect,
    pub close: Rect,
}
impl View {
    pub fn new(w: i32, h: i32, scale: f32, count: usize, active: usize) -> Self {
        let px = |n: f32| (scale * n).round() as i32;
        let space = px(16.);
        let y = px(15.);
        let height = px(86.).min(h / 6);
        let width = (height * 16 / 9).min(w / 4);
        let slots = ((w - px(110.)) / (width + space)).max(1) as usize;
        let n = count.min(slots);
        let start = active.saturating_sub(n / 2).min(count - n);
        let x = (w - (width + space) * n as i32 - px(42.)) / 2;
        let desks = (start..start + n)
            .map(|i| {
                (
                    i,
                    Rect {
                        x: x + (i - start) as i32 * (width + space),
                        y,
                        w: width,
                        h: height,
                    },
                )
            })
            .collect();
        let add = Rect {
            x: x + n as i32 * (width + space),
            y: y + (height - px(42.)) / 2,
            w: px(42.),
            h: px(42.),
        };
        let top = y + height + px(44.);
        let bottom = h - px(62.);
        let area = Rect {
            x: space * 2,
            y: top,
            w: w - 4 * space,
            h: (bottom - top).max(1),
        };
        let footer = Rect {
            x: 0,
            y: bottom,
            w,
            h: h - bottom,
        };
        let button = |x, width| Rect {
            x,
            y: bottom + px(12.),
            w: width,
            h: px(34.),
        };
        let close = button(w - px(75.), px(56.));
        let task = button(w - px(254.), px(171.));
        let filter = button(space, px(155.));
        let cols = (area.w / px(235.).max(1)).clamp(2, 6);
        let rows = (area.h / px(148.).max(1)).clamp(2, 4);
        let capacity = (cols * rows) as usize;
        Self {
            area,
            footer,
            desks,
            add,
            capacity,
            task,
            filter,
            close,
        }
    }
}
#[cfg(test)]
mod tests;
