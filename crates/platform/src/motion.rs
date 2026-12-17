//! Native input timing and pointer paths, adapted from computer.cpp HumanInput.h.
use super::*;

pub(super) fn jitter(p: &Value) -> f64 {
    if p["humanize"] == false || p["instant"] == true || p["motion"] == "instant" {
        return 0.;
    }
    p["jitter"].as_f64().unwrap_or(0.22).clamp(0., 0.6)
}

pub(super) fn delay(base: u64, spread: f64) -> u64 {
    if spread == 0. || base == 0 {
        return base;
    }
    (base as f64 * (1. + (2. * fastrand::f64() - 1.) * spread)).round() as u64
}

pub(super) fn timing(p: &Value, key: &str, base: u64, original: u64) -> u64 {
    p[key].as_u64().unwrap_or_else(|| {
        let spread = jitter(p);
        if spread == 0. {
            original
        } else {
            delay(base, spread)
        }
    })
}

pub(super) struct Path {
    start: (i32, i32),
    end: (i32, i32),
    pub duration: u64,
    pub steps: u64,
    pub spread: f64,
    normal: (f64, f64),
    bend: f64,
    wobble: f64,
}

impl Path {
    pub fn new(start: (i32, i32), end: (i32, i32), p: &Value) -> Self {
        let dx = f64::from(end.0) - f64::from(start.0);
        let dy = f64::from(end.1) - f64::from(start.1);
        let distance = dx.hypot(dy);
        let spread = jitter(p);
        let base = (distance * 0.65).clamp(95., 740.) as u64;
        let duration = if p["instant"] == true || p["motion"] == "instant" || start == end {
            0
        } else {
            timing(p, "duration_ms", base, 140).min(10000)
        };
        let default_steps = if spread > 0. {
            (duration / 16).clamp(5, 48)
        } else {
            14
        };
        let steps = p["steps"].as_u64().unwrap_or(default_steps).clamp(1, 200);
        let normal = (-dy / distance.max(1.), dx / distance.max(1.));
        let bend = (distance * spread * 0.55).min(95.) * (fastrand::f64() * 2. - 1.);
        let wobble = if distance > 80. {
            (spread * 3.).min(1.6)
        } else {
            0.
        };
        Self {
            start,
            end,
            duration,
            steps,
            spread,
            normal,
            bend,
            wobble,
        }
    }
    pub fn point(&self, index: u64) -> (i32, i32) {
        if index == self.steps {
            return self.end;
        }
        let t = index as f64 / self.steps as f64;
        let s = t * t * (3. - 2. * t);
        // Cubic Bézier with both control points offset from the straight path.
        let offset = 3. * s * (1. - s) * (1. - 1.5 * s) * self.bend
            + (std::f64::consts::PI * t).sin() * self.wobble * (2. * fastrand::f64() - 1.);
        let axis = |a: i32, b: i32, n: f64| {
            (f64::from(a) + (f64::from(b) - f64::from(a)) * s + n * offset).round() as i32
        };
        (
            axis(self.start.0, self.end.0, self.normal.0),
            axis(self.start.1, self.end.1, self.normal.1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints_and_explicit_timings_are_exact() {
        let p = json!({"duration_ms":270,"steps":12,"hold_ms":25});
        for end in [(0, 0), (10, -45), (-1300, 700)] {
            let path = Path::new((0, 0), end, &p);
            assert_eq!(path.point(0), (0, 0));
            assert_eq!(path.point(path.steps), end);
            assert_eq!(timing(&p, "hold_ms", 50, 0), 25);
            if end != (0, 0) {
                assert_eq!(path.duration, 270);
            }
        }
        let instant = Path::new((0, 0), (100, 100), &json!({"motion":"instant"}));
        assert_eq!(instant.duration, 0);
    }
    #[test]
    fn variation_is_bounded_and_can_be_disabled() {
        for p in [json!({"humanize":false}), json!({"jitter":0})] {
            let path = Path::new((0, 0), (100, 0), &p);
            assert_eq!(path.point(7), (50, 0));
            assert_eq!(delay(50, path.spread), 50);
            assert_eq!(timing(&p, "hold_ms", 60, 0), 0);
        }
        let path = Path::new((0, 0), (2000, 0), &json!({"jitter":1.0}));
        assert_eq!(path.spread, 0.6);
        for i in 1..path.steps {
            assert!(path.point(i).1.abs() < 100);
            assert!((40..=160).contains(&delay(100, path.spread)));
        }
    }
}
