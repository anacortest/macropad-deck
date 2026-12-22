// Port of frontends/gnome/contacts.js. All timestamps wrap at 32 bits.
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    Move(i32, i32),
    Wheel(i32, i32),
    Swipe(&'static str),
    Action(&'static str),
}
#[derive(Default, Copy, Clone)]
struct Geometry {
    x: f64,
    y: f64,
    span: f64,
}
#[derive(Default, PartialEq)]
enum Mode {
    #[default]
    Idle,
    Move,
    Scroll,
    Pinch,
    Done,
}
#[derive(Default)]
pub struct Pad {
    points: BTreeMap<u32, (f64, f64)>,
    peak: usize,
    last: Geometry,
    start: u32,
    motion: u32,
    mode: Mode,
    pending: Option<(Geometry, u32)>,
}
fn action(options: &Value, key: &str) -> Event {
    Event::Action(match options[key].as_str() {
        Some("left_click") => "left_click",
        Some("double_click") => "double_click",
        Some("right_click") => "right_click",
        Some("middle_click") => "middle_click",
        Some("copy") => "copy",
        Some("paste") => "paste",
        Some("cut") => "cut",
        Some("select_all") => "select_all",
        Some("undo") => "undo",
        None if key == "tap" => "left_click",
        _ => "none",
    })
}
impl Pad {
    pub fn active(&self) -> bool {
        !self.points.is_empty()
    }
    fn geometry(&self) -> Geometry {
        let n = self.points.len() as f64;
        let x = self.points.values().map(|p| p.0).sum::<f64>() / n;
        let y = self.points.values().map(|p| p.1).sum::<f64>() / n;
        let &(a, b) = self.points.values().next().unwrap();
        Geometry {
            x,
            y,
            span: 2. * (x - a).hypot(y - b),
        }
    }
    fn finish(&mut self, c: &Value, out: &mut Vec<Event>) {
        if self.pending.take().is_some() && action(c, "tap") != action(c, "double_tap") {
            out.push(action(c, "tap"))
        }
    }
    pub fn update(
        &mut self,
        c: &Value,
        phase: u32,
        id: u32,
        point: (i32, i32),
        now: u32,
    ) -> Vec<Event> {
        let mut out = vec![];
        if phase == 0 {
            *self = Self::default();
            return out;
        }
        let hold = c["hold_ms"].as_u64().unwrap_or(550) as u32;
        let delay = c["double_tap_ms"].as_u64().unwrap_or(280) as u32;
        let (x, y) = (point.0 as f64, point.1 as f64);
        if self.points.is_empty()
            && self.pending.is_some_and(|(g, t)| {
                now.wrapping_sub(t) >= delay || phase == 1 && (g.x - x).hypot(g.y - y) > 40.
            })
        {
            self.finish(c, &mut out)
        }
        if phase == 1 {
            if self.points.is_empty() {
                self.peak = 0;
                self.start = now;
                self.motion = now;
            }
            self.points.insert(id, (x, y));
            if self.points.len() > self.peak {
                self.peak = self.points.len();
                self.last = self.geometry();
                self.mode = Mode::Idle;
                if self.peak > 1 {
                    self.finish(c, &mut out)
                }
            }
            return out;
        }
        if phase == 4 || phase == 3 {
            if self.points.len() == 1
                && self.peak == 1
                && self.mode == Mode::Idle
                && now.wrapping_sub(self.start) >= hold
            {
                self.mode = Mode::Done;
                self.pending = None;
                out.push(action(c, "hold"))
            }
            if phase == 3
                && self.points.remove(&id).is_some()
                && self.peak == 1
                && self.mode == Mode::Idle
            {
                let single = action(c, "tap");
                let double = action(c, "double_tap");
                if double == Event::Action("none") {
                    out.push(single)
                } else if self.pending.take().is_some() {
                    if single != double {
                        out.push(double)
                    }
                } else {
                    if single == double {
                        out.push(single)
                    }
                    self.pending = Some((self.last, now));
                }
            }
            return out;
        }
        let Some(p) = self.points.get_mut(&id) else {
            return out;
        };
        *p = (x, y);
        if self.points.len() < self.peak || self.mode == Mode::Done {
            return out;
        }
        let g = self.geometry();
        let dx = g.x - self.last.x;
        let dy = g.y - self.last.y;
        let span = g.span - self.last.span;
        let distance = dx.hypot(dy);
        let event = match self.peak {
            1 => {
                if self.mode == Mode::Idle && distance < 12. {
                    return out;
                }
                self.finish(c, &mut out);
                self.mode = Mode::Move;
                let speed = distance / now.wrapping_sub(self.motion).max(8) as f64;
                let gain = c["sensitivity"].as_f64().unwrap_or(2.2)
                    * (1.
                        + c["acceleration"].as_f64().unwrap_or(1.2)
                            * ((speed - 0.15) / 1.15).clamp(0., 1.));
                self.motion = now;
                Event::Move((dx * gain).round() as i32, (dy * gain).round() as i32)
            }
            2 => {
                if self.mode == Mode::Idle {
                    if distance.max(span.abs()) < 14. {
                        return out;
                    }
                    self.mode = if span.abs() > 1.4 * distance {
                        Mode::Pinch
                    } else {
                        Mode::Scroll
                    }
                }
                if self.mode == Mode::Pinch {
                    if span.abs() < 14. {
                        return out;
                    }
                    Event::Wheel(2, span.signum() as i32)
                } else if distance < 14. {
                    return out;
                } else if dx.abs() > dy.abs() {
                    Event::Wheel(1, dx.signum() as i32)
                } else {
                    Event::Wheel(0, -dy.signum() as i32)
                }
            }
            _ => {
                if distance < 42. {
                    return out;
                }
                self.mode = Mode::Done;
                Event::Swipe(if dx.abs() > dy.abs() {
                    if dx < 0. { "left" } else { "right" }
                } else if dy < 0. {
                    "up"
                } else {
                    "down"
                })
            }
        };
        self.last = g;
        out.push(event);
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn timing() {
        let mut p = Pad::default();
        let c = json!({"double_tap":"double_click","hold":"copy"});
        for t in [10, 100] {
            p.update(&c, 1, 1, (0, 0), t);
            let e = p.update(&c, 3, 1, (0, 0), t + 50);
            if t == 10 {
                assert!(e.is_empty())
            } else {
                assert_eq!(e, [Event::Action("double_click")])
            }
        }
        p.update(&c, 1, 1, (0, 0), 300);
        assert_eq!(p.update(&c, 4, 0, (0, 0), 850), [Event::Action("copy")]);
        assert!(p.update(&c, 3, 1, (0, 0), 900).is_empty());
        p.update(&c, 1, 1, (0, 0), 950);
        p.update(&c, 3, 1, (0, 0), 1000);
        assert_eq!(
            p.update(&c, 4, 0, (0, 0), 1300),
            [Event::Action("left_click")]
        );
    }
    #[test]
    fn motion_and_cancel() {
        let mut p = Pad::default();
        let c = json!({"sensitivity":2,"acceleration":0});
        p.update(&c, 1, 1, (0, 0), 1);
        assert!(p.active());
        assert!(p.update(&c, 2, 1, (4, 2), 2).is_empty());
        assert_eq!(p.update(&c, 2, 1, (14, 2), 3), [Event::Move(28, 4)]);
        assert!(p.update(&c, 3, 1, (14, 2), 4).is_empty());
        p.update(&c, 1, 1, (0, 0), 5);
        p.update(&c, 0, 1, (0, 0), 6);
        assert!(p.update(&c, 3, 1, (0, 0), 7).is_empty());
    }
    #[test]
    fn multi() {
        for (n, end, event) in [
            (2, (0, 36), Event::Wheel(0, -1)),
            (2, (-20, 0), Event::Wheel(2, 1)),
            (3, (-150, 0), Event::Swipe("left")),
        ] {
            let mut p = Pad::default();
            let c = json!({});
            for i in 0..n {
                p.update(&c, 1, i, (100 * i as i32, 0), 1);
            }
            assert_eq!(p.update(&c, 2, 0, end, 2), [event]);
            for i in 0..n {
                assert!(p.update(&c, 3, i, (0, 0), 3).is_empty())
            }
        }
    }
}
