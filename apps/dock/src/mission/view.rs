use super::{
    Overview, Rect, Target,
    paint::{BLUE, DARK, DIM, WHITE},
};
use anyhow::Result;

impl Overview {
    pub(super) fn hit(&self, x: i32, y: i32) -> Target {
        for (i, tile) in self.tiles.iter().enumerate() {
            if tile.image.contains(x, y) || tile.caption.contains(x, y) {
                return Target::Window(i);
            }
        }
        let v = &self.view;
        for &(i, r) in &v.desks {
            if r.pad(self.canvas.px(7.)).contains(x, y) {
                return Target::Desktop(i);
            }
        }
        if v.add.contains(x, y) {
            return if self.desktops.can_switch() {
                Target::Add
            } else {
                Target::Task
            };
        }
        for (target, r) in [
            (Target::Task, v.task),
            (Target::Filter, v.filter),
            (Target::Exit, v.close),
        ] {
            if r.contains(x, y) {
                return target;
            }
        }
        if self.visible.len() > v.capacity {
            let (left, right) = self.page_buttons();
            if left.contains(x, y) {
                return Target::Previous;
            }
            if right.contains(x, y) {
                return Target::Next;
            }
        }
        Target::None
    }

    fn desk_name(&self, i: usize) -> String {
        let name = &self.desktops.items[i].name;
        if name.is_empty() {
            format!(
                "{} {}",
                if self.ru {
                    "Рабочий стол"
                } else {
                    "Desktop"
                },
                i + 1
            )
        } else {
            name.clone()
        }
    }

    fn strip(&mut self) {
        let c = &self.canvas;
        if let Some((_, first)) = self.view.desks.first()
            && first.x > c.px(235.)
        {
            let logo = Rect {
                x: c.px(18.),
                y: first.y + first.h / 2 - c.px(25.),
                w: c.px(196.),
                h: c.px(26.),
            };
            c.text("DockTempo", logo, 2, WHITE);
            c.text(
                "Powered by MacUniverse IT",
                Rect {
                    y: logo.y + logo.h,
                    ..logo
                },
                0,
                DIM,
            );
        }
        let mut frames = Vec::new();
        for &(index, r) in &self.view.desks {
            let current = index == self.desktops.current;
            let hover = self.hover == Target::Desktop(index);
            c.panel(
                r.pad(c.px(3.)),
                12.,
                if current { BLUE } else { WHITE },
                if current || hover { 1. } else { 0.12 },
            );
            c.panel(
                r,
                10.,
                [0x335579, 0x453e77, 0x215d61, 0x664451][index % 4],
                1.,
            );
            let mut ids = self
                .sources
                .iter()
                .filter(|s| s.desktop.unwrap_or(self.desktops.current) == index && !s.protected)
                .take(4)
                .map(|s| s.hwnd)
                .collect::<Vec<_>>();
            let n = ids.len() as i32;
            for (i, hwnd) in ids.drain(..).enumerate() {
                let i = i as i32;
                let cols = n.min(2);
                let cell = Rect {
                    x: r.x + i % cols * r.w / cols,
                    y: r.y + i / cols * r.h / (1 + (n > 2) as i32),
                    w: r.w / cols,
                    h: r.h / (1 + (n > 2) as i32),
                };
                frames.push((hwnd, cell.pad(-c.px(5.))));
            }
            c.text(
                &self.desk_name(index),
                Rect {
                    x: r.x,
                    y: r.y + r.h + c.px(4.),
                    w: r.w,
                    h: c.px(25.),
                },
                0,
                if current { WHITE } else { DIM },
            );
        }
        self.strip
            .sync(&frames.iter().map(|(h, _)| *h).collect::<Vec<_>>());
        for (hwnd, r) in frames {
            self.strip.place_preview(hwnd, r.native(), 235);
        }
        self.button(
            Target::Add,
            self.view.add,
            if self.desktops.can_switch() {
                "＋"
            } else {
                "…"
            },
        );
    }
    fn button(&self, action: Target, r: Rect, label: &str) {
        let c = &self.canvas;
        let hover = self.hover == action;
        c.panel(r, 11., WHITE, if hover { 0.25 } else { 0.105 });
        c.text(label, r, if action == Target::Add { 2 } else { 0 }, WHITE);
    }

    fn page_buttons(&self) -> (Rect, Rect) {
        let c = &self.canvas;
        let width = (self.view.task.x - self.view.filter.x - self.view.filter.w).min(c.px(355.));
        let mid = (self.view.filter.x + self.view.filter.w + self.view.task.x) / 2;
        let rect = |x| Rect {
            x,
            w: c.px(30.),
            ..self.view.task
        };
        (rect(mid - width / 2), rect(mid + width / 2 - c.px(30.)))
    }

    fn footer(&self) {
        let c = &self.canvas;
        let v = &self.view;
        let filter = match (self.local_only, self.ru) {
            (true, true) => "Текущий стол",
            (false, true) => "Все столы",
            (true, false) => "Current desktop",
            _ => "All desktops",
        };
        self.button(
            Target::Filter,
            v.filter,
            &format!("{}  ·  {}", filter, self.visible.len()),
        );
        self.button(
            Target::Task,
            v.task,
            if self.ru {
                "Представление задач"
            } else {
                "Task View"
            },
        );
        self.button(Target::Exit, v.close, "Esc");
        let (left, right) = self.page_buttons();
        let pages = self.visible.len().div_ceil(v.capacity);
        let hint = if !self.query.is_empty() {
            format!("⌕   {}", self.query)
        } else if pages > 1 {
            format!("{} / {}    ·    PgUp   PgDn", self.select.page + 1, pages)
        } else if self.ru {
            "Начните ввод для поиска     ·     ← ↑ ↓ →    Выбор     ·     Enter    Открыть".into()
        } else {
            "Type to search     ·     ← ↑ ↓ →    Select     ·     Enter    Open".into()
        };
        let mut middle = Rect {
            x: v.filter.x + v.filter.w + c.px(12.),
            y: v.footer.y,
            w: 0,
            h: v.footer.h,
        };
        middle.w = v.task.x - middle.x - c.px(12.);
        if pages > 1 {
            self.button(Target::Previous, left, "‹");
            self.button(Target::Next, right, "›");
            middle.x = left.x + left.w;
            middle.w = right.x - middle.x;
        }
        c.text(
            &hint,
            middle,
            0,
            if self.query.is_empty() { DIM } else { WHITE },
        );
    }

    fn tile(&mut self, n: usize, i: usize) {
        let src = &self.sources[i];
        let t = self.tiles[n];
        let desk = src
            .desktop
            .filter(|_| self.desktops.items.len() > 1)
            .map(|id| self.desk_name(id));
        let c = &mut self.canvas;
        let selected = self.select.index == n;
        let r = t.image;
        c.panel(r.pad(c.px(5.)), 8., 0x02060d, 0.44);
        c.panel(
            r.pad(c.px(3.)),
            6.,
            if selected { BLUE } else { WHITE },
            if selected { 1. } else { 0.14 },
        );
        c.panel(r, 3., DARK, 1.);
        if src.protected || self.live.place_preview(src.hwnd, r.native(), 255).is_none() {
            let size = c.px(40.).min(r.h / 2);
            c.icon(
                &src.app_id,
                Rect {
                    x: r.x + (r.w - size) / 2,
                    y: r.y + r.h / 2 - size,
                    w: size,
                    h: size,
                },
            );
            let msg = if src.protected && self.ru {
                "Защищённое окно"
            } else if src.protected {
                "Protected window"
            } else {
                &src.app
            };
            c.text(
                msg,
                Rect {
                    x: r.x,
                    y: r.y + r.h / 2,
                    w: r.w,
                    h: r.h / 2,
                },
                1,
                DIM,
            );
        }
        let mut label = if src.title.is_empty() {
            src.app.clone()
        } else {
            src.title.clone()
        };
        if src.minimized {
            label.insert_str(0, "↓  ");
        }
        if let Some(name) = desk {
            label = format!("{name}  ·  {label}");
        }
        let width = (c.px(45.) + c.px(7.5) * label.chars().count() as i32).min(t.caption.w);
        let rect = Rect {
            x: t.caption.x + (t.caption.w - width) / 2,
            y: t.caption.y + c.px(6.),
            w: width,
            h: t.caption.h - c.px(6.),
        };
        c.panel(rect, 10., if selected { 0x196dc9 } else { 0x0a1223 }, 0.95);
        let icon = rect.h.min(c.px(17.));
        c.icon(
            &src.app_id,
            Rect {
                x: rect.x + c.px(7.),
                y: rect.y + (rect.h - icon) / 2,
                w: icon,
                h: icon,
            },
        );
        c.text(
            &label,
            Rect {
                x: rect.x + icon + c.px(11.),
                w: rect.w - icon - c.px(19.),
                ..rect
            },
            0,
            WHITE,
        );
    }

    pub(super) fn draw(&mut self) -> Result<()> {
        let current = self.page().to_vec();
        let frames = current
            .iter()
            .map(|i| &self.sources[*i])
            .filter(|s| !s.protected)
            .map(|s| s.hwnd)
            .collect::<Vec<_>>();
        self.live.sync(&frames);
        self.canvas.begin(self.w, self.h);
        self.canvas.panel(
            Rect {
                x: 0,
                y: 0,
                w: self.w,
                h: self.view.area.y - self.canvas.px(12.),
            },
            0.,
            0x080f20,
            0.63,
        );
        self.strip();
        if self.tiles.is_empty() {
            self.canvas.text(
                if self.ru {
                    "Нет подходящих окон"
                } else {
                    "No matching windows"
                },
                self.view.area,
                2,
                WHITE,
            );
        }
        for (n, i) in current.into_iter().enumerate().take(self.tiles.len()) {
            self.tile(n, i);
        }
        self.footer();
        self.canvas.end()?;
        Ok(())
    }
}
