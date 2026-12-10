//! 1:1 port of `packages/app/src/session/session-ownership.ts`.

use std::cell::RefCell;
use std::rc::Rc;

type SessionKeyFn = Box<dyn Fn() -> String>;

struct Inner {
    session_key: SessionKeyFn,
    current: String,
    generation: u64,
}

impl Inner {
    fn transition(&mut self) {
        let next = (self.session_key)();
        if next == self.current {
            return;
        }
        self.current = next;
        self.generation += 1;
    }
}

#[derive(Clone)]
pub struct SessionOwnership {
    inner: Rc<RefCell<Inner>>,
}

#[derive(Clone)]
pub struct CapturedOwnership {
    pub key: String,
    captured: u64,
    inner: Rc<RefCell<Inner>>,
}

impl CapturedOwnership {
    pub fn current(&self) -> bool {
        let mut inner = self.inner.borrow_mut();
        inner.transition();
        inner.generation == self.captured
    }

    pub fn run<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        let mut inner = self.inner.borrow_mut();
        inner.transition();
        if inner.generation != self.captured {
            return None;
        }
        drop(inner);
        Some(action())
    }
}

impl SessionOwnership {
    pub fn key(&self) -> String {
        let mut inner = self.inner.borrow_mut();
        inner.transition();
        format!("{}:{}", inner.generation, inner.current)
    }

    pub fn capture(&self) -> CapturedOwnership {
        let mut inner = self.inner.borrow_mut();
        inner.transition();
        let captured = inner.generation;
        let key = format!("{captured}:{}", inner.current);
        CapturedOwnership {
            key,
            captured,
            inner: Rc::clone(&self.inner),
        }
    }

    pub fn dispose(&self) {
        self.inner.borrow_mut().generation += 1;
    }
}

pub fn create_session_ownership(session_key: impl Fn() -> String + 'static) -> SessionOwnership {
    let initial = session_key();
    SessionOwnership {
        inner: Rc::new(RefCell::new(Inner {
            session_key: Box::new(session_key),
            current: initial,
            generation: 0,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_work_captured_by_a_previous_session() {
        let key = Rc::new(RefCell::new("session-a".to_string()));
        let key_reader = Rc::clone(&key);
        let ownership = create_session_ownership(move || key_reader.borrow().clone());
        let captured = ownership.capture();
        let mut ran = false;

        *key.borrow_mut() = "session-b".to_string();

        assert!(!captured.current());
        assert_eq!(
            captured.run(|| {
                ran = true;
                true
            }),
            None
        );
        assert!(!ran);
        ownership.dispose();
    }
}
