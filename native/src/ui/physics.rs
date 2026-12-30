//! Frame-rate independent motion, free of renderer and platform dependencies.
pub fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

pub fn bezier(t: f32, a: [f32; 2], b: [f32; 2]) -> f32 {
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let curve = |u: f32, x: f32, y: f32| 3. * u * (1. - u) * ((1. - u) * x + u * y) + u * u * u;
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..12 {
        let u = (hi + lo) * 0.5;
        if curve(u, a[0], b[0]) < t {
            lo = u
        } else {
            hi = u
        }
    }
    curve((lo + hi) * 0.5, a[1], b[1])
}
pub fn material(t: f32) -> f32 {
    bezier(t, [0.2, 0.], [0., 1.])
}
pub fn keyframes(t: f32, points: &[(f32, f32)]) -> f32 {
    for p in points.windows(2) {
        if t <= p[1].0 {
            let u = smooth(((t - p[0].0) / (p[1].0 - p[0].0)).clamp(0., 1.));
            return p[0].1 + u * (p[1].1 - p[0].1);
        }
    }
    points.last().map_or(0., |v| v.1)
}
#[derive(Clone, Copy)]
pub(super) struct Spring {
    pub x: f32,
    v: f32,
    last: f64,
}
impl Spring {
    pub fn new(x: f32, last: f64) -> Self {
        Self { x, v: 0., last }
    }
    pub fn update(&mut self, target: f32, now: f64, k: f32, damping: f32, enabled: bool) -> bool {
        // Retain velocity on a reversal. Break long frames into stable steps.
        let mut dt = ((now - self.last) as f32).clamp(0., 0.05);
        self.last = now;
        if enabled {
            while dt > 0. {
                let step = dt.min(1. / 240.);
                self.v += ((target - self.x) * k - self.v * damping) * step;
                self.x += self.v * step;
                dt -= step;
            }
            if (self.x - target).abs() > 0.0008 || self.v.abs() > 0.009 {
                return true;
            }
        }
        self.x = target;
        self.v = 0.;
        false
    }
}

#[derive(Clone, Copy)]
pub(super) struct Tween {
    origin: f32,
    target: f32,
    since: f64,
}
impl Tween {
    pub fn new(value: f32, now: f64) -> Self {
        Self {
            origin: value,
            target: value,
            since: now,
        }
    }
    pub fn sample(&mut self, target: f32, now: f64, seconds: f32) -> f32 {
        if seconds <= 0. {
            *self = Self::new(target, now);
            return target;
        }
        let t = ((now - self.since) as f32 / seconds).clamp(0., 1.);
        let value = if t >= 1. {
            self.target
        } else {
            self.origin + t * (self.target - self.origin)
        };
        if self.target != target {
            self.origin = value;
            self.target = target;
            self.since = now;
        }
        value
    }
}
