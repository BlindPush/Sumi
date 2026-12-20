// Coordinates are physical desktop pixels, including monitors left of the primary.
#[derive(Default, Clone, Copy)]
pub struct Bar {
    pub x: i32,
    pub side: i32,
    pub font_px: i32,
    pub step: i32,
    pub width: i32,
    pub icon: i32,
    before: i32,
}
impl Bar {
    pub fn at(
        cursor: i32,
        left: i32,
        right: i32,
        scale: f64,
        count: usize,
        expanded: bool,
    ) -> Self {
        let side = (28.0 * scale).round().max(20.) as i32;
        let step = (44. * scale).round() as i32;
        let anchor = (cursor + 8).clamp(left, (right - side).max(left));
        let before = (((anchor + side + step * count as i32 - right).max(0) + step - 1) / step)
            .min(count as i32);
        let width = if expanded {
            side + step * count as i32
        } else {
            side
        };
        let icon = if expanded { before * step } else { 0 };
        let x = (anchor - icon).clamp(left, (right - width).max(left));
        Bar {
            x,
            side,
            font_px: (14.0 * scale).round() as i32,
            step,
            width,
            icon,
            before,
        }
    }
    pub fn item(&self, index: i32) -> i32 {
        index * self.step + if index >= self.before { self.side } else { 0 }
    }
    pub fn hit(&self, x: i32) -> i32 {
        if x < 0
            || x >= self.width
            || self.step == 0
            || (self.icon..self.icon + self.side).contains(&x)
        {
            return -1;
        }
        if x < self.icon {
            x / self.step
        } else {
            (x - self.side) / self.step
        }
    }
}
pub fn bounds(a: (i32, i32), b: (i32, i32)) -> [i32; 4] {
    [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_type_uses_the_monitor_scale_once() {
        for (scale, expected) in [(1., 14), (1.25, 18), (1.5, 21), (1.75, 25), (2., 28)] {
            let bar = Bar::at(400, 0, 1920, scale, 7, true);
            assert_eq!(bar.font_px, expected);
            assert!(2 * bar.font_px + 8 <= bar.step);
            assert!(bar.font_px + 8 <= bar.side);
        }
    }
    #[test]
    fn edge_alignment() {
        for scale in [1., 1.25, 1.5, 2.] {
            for cursor in -1920..0 {
                let closed = Bar::at(cursor, -1920, 0, scale, 7, false);
                let open = Bar::at(cursor, -1920, 0, scale, 7, true);
                assert_eq!(closed.x, open.x + open.icon);
                assert!(open.x >= -1920 && open.x + open.width <= 0);
                assert_eq!(open.hit(open.icon + open.side / 2), -1);
                for i in 0..7 {
                    assert_eq!(open.hit(open.item(i) + open.step / 2), i);
                }
            }
        }
    }
    #[test]
    fn drag_in_all_directions() {
        for (a, b) in [
            ((-210, -10), (42, 190)),
            ((42, 190), (-210, -10)),
            ((-210, 190), (42, -10)),
            ((42, -10), (-210, 190)),
        ] {
            assert_eq!(bounds(a, b), [-210, -10, 42, 190]);
        }
    }
}

// The common interior and the exterior stay untouched. Only edges that moved,
// plus a 3-pixel outline, need invalidation on a new pointer position.
pub fn dirty(a: [i32; 4], b: [i32; 4]) -> Vec<[i32; 4]> {
    let [x, y, r, d] = a;
    let [u, v, s, t] = b;
    let mut out = Vec::with_capacity(4);
    let left = x.min(u) - 3;
    let top = y.min(v) - 3;
    let right = r.max(s) + 3;
    let bottom = d.max(t) + 3;
    if x != u {
        out.push([left, top, x.max(u) + 3, bottom]);
    }
    if y != v {
        out.push([left, top, right, y.max(v) + 3]);
    }
    if r != s {
        out.push([r.min(s) - 3, top, right, bottom]);
    }
    if d != t {
        out.push([left, d.min(t) - 3, right, bottom]);
    }
    out
}
#[cfg(test)]
mod damage_tests {
    use super::*;
    #[test]
    fn large_drag_only_repaints_edges() {
        let a = [100, 100, 3300, 2030];
        assert!(dirty(a, a).is_empty());
        let d = dirty(a, [100, 100, 3301, 2031]);
        assert_eq!(d.len(), 2);
        assert!(d.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum::<i32>() < 40000);
    }
    #[test]
    fn reversed_drag_damage_is_complete() {
        let paint = |r: [i32; 4], x: i32, y: i32| {
            if x >= r[0] && x < r[2] && y >= r[1] && y < r[3] {
                2
            } else if x >= r[0] - 3 && x < r[2] + 3 && y >= r[1] - 3 && y < r[3] + 3 {
                1
            } else {
                0
            }
        };
        for start in [(2, 6), (14, 14), (-3, 0)] {
            for new in [(5, 7), (20, 15), (-8, 10), (4, 4), start] {
                let a = bounds(start, (9, 12));
                let b = bounds(start, new);
                let damage = dirty(a, b);
                for x in -13..28 {
                    for y in -10..24 {
                        if paint(a, x, y) != paint(b, x, y) {
                            assert!(damage.iter().any(|r| paint(*r, x, y) == 2));
                        }
                    }
                }
            }
        }
    }
}

// Keep this in sync with the CSS radius of .shell (9 logical pixels).
pub fn corner_diameter(dpi: u32, width: i32, height: i32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi };
    let diameter = ((18u64 * dpi as u64 + 48) / 96) as i32;
    diameter.min(width).min(height).max(1)
}
#[cfg(test)]
mod frame_tests {
    use super::*;
    #[test]
    fn round_window_at_different_scales() {
        for (dpi, pixels) in [
            (0, 18),
            (96, 18),
            (120, 23),
            (144, 27),
            (168, 32),
            (192, 36),
        ] {
            assert_eq!(corner_diameter(dpi, 460, 460), pixels);
        }
        assert_eq!(corner_diameter(144, 26, 400), 26);
    }
}
