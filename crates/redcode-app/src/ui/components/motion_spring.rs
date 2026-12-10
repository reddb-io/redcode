//! 1:1 port of `packages/ui/src/components/motion-spring.tsx`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpringOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounce: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damping: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity: Option<f64>,
}

/// Stateful spring progress model matching `useSpring(target, options, snapKey)`.
#[derive(Clone, Debug)]
pub struct SpringController<K: PartialEq> {
    value: f64,
    target: f64,
    velocity: f64,
    options: Option<SpringOptions>,
    snap_key: Option<K>,
    disposed: bool,
}

impl<K: PartialEq> SpringController<K> {
    pub fn new(initial: f64, options: Option<SpringOptions>, snap_key: Option<K>) -> Self {
        let velocity = options.and_then(|o| o.velocity).unwrap_or(0.0);
        Self {
            value: initial,
            target: initial,
            velocity,
            options,
            snap_key,
            disposed: false,
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    pub fn options(&self) -> Option<SpringOptions> {
        self.options
    }

    /// Updates target without jumping; the value smoothly animates on subsequent `step(dt_secs)` calls.
    pub fn set_target(&mut self, next: f64) {
        if self.disposed {
            return;
        }
        self.target = next;
    }

    /// Updates the snap context key. When it changes, immediately snaps value to current target
    /// without animating across the state boundary.
    pub fn set_snap_key(&mut self, next_snap: K) {
        if self.disposed {
            return;
        }
        if self.snap_key.as_ref() != Some(&next_snap) {
            self.snap_key = Some(next_snap);
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    /// Updates both target and optional snap key together (mirrors `createComputed`).
    pub fn update(&mut self, next_target: f64, next_snap: Option<K>) {
        if self.disposed {
            return;
        }
        self.target = next_target;
        if let Some(key) = next_snap
            && self.snap_key.as_ref() != Some(&key)
        {
            self.snap_key = Some(key);
            self.value = next_target;
            self.velocity = 0.0;
        }
    }

    pub fn set_options(&mut self, next: Option<SpringOptions>) {
        if self.disposed || self.options == next {
            return;
        }
        self.options = next;
    }

    /// Advances the damped harmonic oscillator by `dt_secs`.
    pub fn step(&mut self, dt_secs: f64) -> f64 {
        if self.disposed || dt_secs <= 0.0 {
            return self.value;
        }
        let (stiffness, damping, mass) = self.resolved_physics();
        let displacement = self.value - self.target;
        let force = -stiffness * displacement - damping * self.velocity;
        let accel = force / mass;
        self.velocity += accel * dt_secs;
        self.value += self.velocity * dt_secs;
        if (self.value - self.target).abs() < 1e-4 && self.velocity.abs() < 1e-4 {
            self.value = self.target;
            self.velocity = 0.0;
        }
        self.value
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }

    fn resolved_physics(&self) -> (f64, f64, f64) {
        let opt = self.options.unwrap_or_default();
        let mass = opt.mass.unwrap_or(1.0).max(1e-6);
        if let Some(duration) = opt.visual_duration {
            let bounce = opt.bounce.unwrap_or(0.0).clamp(-0.95, 0.95);
            let omega = std::f64::consts::TAU / (duration.max(1e-3) * 2.0);
            let stiffness = omega * omega * mass;
            let damping_ratio = 1.0 - bounce;
            let damping = 2.0 * damping_ratio * (stiffness * mass).sqrt();
            return (stiffness, damping, mass);
        }
        let stiffness = opt.stiffness.unwrap_or(100.0);
        let damping = opt.damping.unwrap_or(10.0);
        (stiffness, damping, mass)
    }
}

pub fn use_spring<K: PartialEq>(
    initial: f64,
    options: Option<SpringOptions>,
    snap_key: Option<K>,
) -> SpringController<K> {
    SpringController::new(initial, options, snap_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_spring_progress_when_session_changes() {
        let mut spring = use_spring(
            0.0,
            Some(SpringOptions {
                visual_duration: Some(0.3),
                bounce: Some(0.0),
                ..Default::default()
            }),
            Some("session-a"),
        );

        spring.set_target(1.0);
        assert_eq!(spring.value(), 0.0);

        spring.set_snap_key("session-b");
        assert_eq!(spring.value(), 1.0);
        spring.dispose();
    }
}
