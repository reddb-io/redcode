//! 1:1 port of `packages/app/src/runtime/animated-presence.ts`.

#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedPresenceState<T, I> {
    pub identity: Option<I>,
    pub show: bool,
    pub animate: bool,
    pub value: Option<T>,
    pub started: f64,
    pub remaining: f64,
}

#[derive(Clone, Debug)]
pub struct AnimatedPresence<T, I> {
    minimum_duration: f64,
    has_identity: bool,
    state: AnimatedPresenceState<T, I>,
}

impl<T: Clone, I: Clone + PartialEq> AnimatedPresence<T, I> {
    pub fn new(
        initial_value: Option<T>,
        initial_identity: Option<I>,
        minimum_duration: f64,
        now_ms: f64,
    ) -> Self {
        let has_identity = initial_identity.is_some();
        let show = initial_value.is_some();
        Self {
            minimum_duration,
            has_identity,
            state: AnimatedPresenceState {
                identity: initial_identity,
                show,
                animate: false,
                value: initial_value,
                started: now_ms,
                remaining: 0.0,
            },
        }
    }

    pub fn show(&self) -> bool {
        self.state.show
    }

    pub fn present(&self) -> bool {
        self.state.show
    }

    pub fn animate(&self) -> bool {
        self.state.animate
    }

    pub fn value(&self) -> Option<&T> {
        self.state.value.as_ref()
    }

    pub fn remaining_ms(&self) -> f64 {
        self.state.remaining
    }

    /// Recomputes presence state for a new `(value, identity)` at timestamp `now_ms`.
    pub fn update(&mut self, current: Option<T>, current_identity: Option<I>, now_ms: f64) {
        let same = !self.has_identity || self.state.identity == current_identity;
        let started = if same && self.state.show {
            self.state.started
        } else {
            now_ms
        };

        let remaining = if current.is_none() && same && self.state.show {
            (self.minimum_duration - (now_ms - started)).max(0.0)
        } else {
            0.0
        };

        let show = current.is_some() || remaining > 0.0;
        let animate = same && (self.state.animate || self.state.show != show);
        let value = current.or_else(|| if same { self.state.value.clone() } else { None });

        self.state = AnimatedPresenceState {
            identity: current_identity,
            show,
            animate,
            value,
            started,
            remaining,
        };
    }

    pub fn set_value(&mut self, current: Option<T>, now_ms: f64) {
        let identity = self.state.identity.clone();
        self.update(current, identity, now_ms);
    }
}

pub fn create_animated_presence<T: Clone, I: Clone + PartialEq>(
    initial_value: Option<T>,
    initial_identity: Option<I>,
    minimum_duration: f64,
    now_ms: f64,
) -> AnimatedPresence<T, I> {
    AnimatedPresence::new(initial_value, initial_identity, minimum_duration, now_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animates_visibility_changes_without_animating_initial_presence() {
        let mut presence = create_animated_presence::<&str, ()>(Some("steer"), None, 0.0, 0.0);

        assert!(presence.show());
        assert!(!presence.animate());
        assert_eq!(presence.value(), Some(&"steer"));
        assert!(presence.present());

        presence.set_value(Some("queue"), 10.0);
        assert!(!presence.animate());
        assert_eq!(presence.value(), Some(&"queue"));

        presence.set_value(None, 20.0);
        assert!(!presence.show());
        assert!(presence.animate());
        assert_eq!(presence.value(), Some(&"queue"));

        presence.set_value(Some("steer"), 30.0);
        assert!(presence.show());
        assert!(presence.animate());
        assert_eq!(presence.value(), Some(&"steer"));
    }

    #[test]
    fn animates_first_appearance_when_initially_hidden() {
        let mut presence = create_animated_presence::<&str, ()>(None, None, 0.0, 0.0);

        assert!(!presence.show());
        assert!(!presence.animate());
        assert!(!presence.present());

        presence.set_value(Some("steer"), 10.0);
        assert!(presence.show());
        assert!(presence.animate());
        assert_eq!(presence.value(), Some(&"steer"));
    }

    #[test]
    fn does_not_animate_visibility_changes_across_identities() {
        let mut presence =
            create_animated_presence::<&str, &str>(Some("visible"), Some("a"), 0.0, 0.0);

        assert!(!presence.animate());
        presence.update(None, Some("b"), 10.0);
        assert!(!presence.animate());

        presence.update(Some("visible"), Some("b"), 20.0);
        assert!(presence.animate());
    }
}
