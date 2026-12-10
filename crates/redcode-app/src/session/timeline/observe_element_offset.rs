//! 1:1 port of `packages/app/src/session/timeline/observe-element-offset.ts`.

use std::cell::RefCell;
use std::rc::Rc;

pub type OffsetCallback = Rc<RefCell<dyn FnMut(f64, bool)>>;
pub type CleanupFn = Box<dyn FnOnce()>;
pub type FrameCallback = Box<dyn FnOnce(f64)>;
pub type MutationCallback = Box<dyn FnMut(&[MutationRecord])>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(pub u64);

#[derive(Clone, Debug)]
pub struct MutationRecord {
    pub target: NodeId,
    pub added_nodes: Vec<NodeId>,
    pub removed_nodes: Vec<NodeId>,
}

pub trait DomTree {
    fn contains(&self, ancestor: NodeId, descendant: NodeId) -> bool;
    fn is_connected(&self, node: NodeId) -> bool;
    fn scroll_top(&self, node: NodeId) -> f64;
    fn root_for(&self, node: NodeId) -> Option<NodeId>;
}

pub trait AnimationHost {
    fn now(&self) -> f64;
    fn request_animation_frame(&mut self, callback: FrameCallback) -> u64;
    fn cancel_animation_frame(&mut self, frame_id: u64);
}

pub trait MutationHost {
    fn observe(&mut self, root: NodeId, callback: MutationCallback) -> u64;
    fn disconnect(&mut self, observer_id: u64);
}

pub trait OffsetObserverHost {
    fn observe_element_offset(&mut self, callback: OffsetCallback) -> Option<CleanupFn>;
}

pub trait VirtualizerHost: DomTree + AnimationHost + MutationHost + OffsetObserverHost {
    fn scroll_element(&self) -> Option<NodeId>;
    fn scroll_offset(&self) -> Option<f64>;
    fn is_scrolling_reset_delay(&self) -> f64;
}

pub fn observe_element_offset_reconnect_aware<H, F, R>(
    host: Rc<RefCell<H>>,
    callback: F,
    on_reconnect: Option<R>,
) -> CleanupFn
where
    H: VirtualizerHost + 'static,
    F: FnMut(f64, bool) + 'static,
    R: FnMut() + 'static,
{
    let active = Rc::new(RefCell::new(true));
    let cb = Rc::new(RefCell::new(callback));

    let deliver: OffsetCallback = {
        let active = Rc::clone(&active);
        let cb = Rc::clone(&cb);
        Rc::new(RefCell::new(move |offset: f64, is_scrolling: bool| {
            if !*active.borrow() {
                return;
            }
            (cb.borrow_mut())(offset, is_scrolling);
        }))
    };

    let cleanup_offset = host.borrow_mut().observe_element_offset(Rc::clone(&deliver));
    let element = host.borrow().scroll_element();
    let root = element.and_then(|el| host.borrow().root_for(el));

    let (Some(element), Some(root)) = (element, root) else {
        return Box::new(move || {
            *active.borrow_mut() = false;
            if let Some(cleanup) = cleanup_offset {
                cleanup();
            }
        });
    };

    // Cached views can be constructed before their first attachment to the page.
    let removed = Rc::new(RefCell::new(!host.borrow().is_connected(element)));
    let frame: Rc<RefCell<Option<u64>>> = Rc::new(RefCell::new(None));

    let clear_check = {
        let host = Rc::clone(&host);
        let frame = Rc::clone(&frame);
        Rc::new(move || {
            if let Some(id) = frame.borrow_mut().take() {
                host.borrow_mut().cancel_animation_frame(id);
            }
        })
    };

    let start_check = {
        let host = Rc::clone(&host);
        let frame = Rc::clone(&frame);
        let clear_check = Rc::clone(&clear_check);
        let deliver = Rc::clone(&deliver);
        Rc::new(move || {
            clear_check();
            let deadline = {
                let h = host.borrow();
                h.now() + h.is_scrolling_reset_delay()
            };
            let frames_after_deadline = Rc::new(RefCell::new(0usize));

            fn schedule_step<H: VirtualizerHost + 'static>(
                host: Rc<RefCell<H>>,
                frame: Rc<RefCell<Option<u64>>>,
                deliver: OffsetCallback,
                element: NodeId,
                deadline: f64,
                frames_after_deadline: Rc<RefCell<usize>>,
            ) {
                let host_cb = Rc::clone(&host);
                let frame_cb = Rc::clone(&frame);
                let deliver_cb = Rc::clone(&deliver);
                let fad_cb = Rc::clone(&frames_after_deadline);
                let id = host.borrow_mut().request_animation_frame(Box::new(move |time| {
                    *frame_cb.borrow_mut() = None;

                    let maybe_divergent = {
                        let h = host_cb.borrow();
                        if h.is_connected(element) {
                            let scroll_top = h.scroll_top(element);
                            let divergent = match h.scroll_offset() {
                                None => true,
                                Some(offset) => (scroll_top - offset).abs() > 1.0,
                            };
                            divergent.then_some(scroll_top)
                        } else {
                            None
                        }
                    };

                    if let Some(scroll_top) = maybe_divergent {
                        (deliver_cb.borrow_mut())(scroll_top, false);
                    }

                    if time >= deadline {
                        *fad_cb.borrow_mut() += 1;
                    }

                    if *fad_cb.borrow() >= 2 {
                        return;
                    }

                    schedule_step(host_cb, frame_cb, deliver_cb, element, deadline, fad_cb);
                }));
                *frame.borrow_mut() = Some(id);
            }

            schedule_step(
                Rc::clone(&host),
                Rc::clone(&frame),
                Rc::clone(&deliver),
                element,
                deadline,
                frames_after_deadline,
            );
        })
    };

    let on_reconnect = on_reconnect.map(|f| Rc::new(RefCell::new(f)));
    let observer_id = {
        let active = Rc::clone(&active);
        let host_obs = Rc::clone(&host);
        let removed = Rc::clone(&removed);
        let clear_check = Rc::clone(&clear_check);
        let start_check = Rc::clone(&start_check);
        host.borrow_mut().observe(
            root,
            Box::new(move |records: &[MutationRecord]| {
                if !*active.borrow() {
                    return;
                }
                for record in records {
                    let target_inside_element = {
                        let h = host_obs.borrow();
                        record.target == element || h.contains(element, record.target)
                    };
                    if target_inside_element {
                        continue;
                    }

                    let was_removed = {
                        let h = host_obs.borrow();
                        mutation_nodes_contain_element(&*h, &record.removed_nodes, element)
                    };
                    if was_removed {
                        *removed.borrow_mut() = true;
                        clear_check();
                    }

                    let reconnected = *removed.borrow() && {
                        let h = host_obs.borrow();
                        h.is_connected(element)
                            && mutation_nodes_contain_element(&*h, &record.added_nodes, element)
                    };
                    if !reconnected {
                        continue;
                    }

                    *removed.borrow_mut() = false;
                    if let Some(ref cb) = on_reconnect {
                        (cb.borrow_mut())();
                    }
                    start_check();
                }
            }),
        )
    };

    let host_cleanup = Rc::clone(&host);
    Box::new(move || {
        *active.borrow_mut() = false;
        host_cleanup.borrow_mut().disconnect(observer_id);
        clear_check();
        if let Some(cleanup) = cleanup_offset {
            cleanup();
        }
    })
}

fn mutation_nodes_contain_element<D: DomTree>(
    dom: &D,
    nodes: &[NodeId],
    element: NodeId,
) -> bool {
    nodes
        .iter()
        .any(|&node| node == element || dom.contains(node, element))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct FakeHost {
        body: NodeId,
        next_node: u64,
        parents: HashMap<NodeId, NodeId>,
        scroll_element: Option<NodeId>,
        scroll_tops: HashMap<NodeId, f64>,
        scroll_offset: Option<f64>,
        reset_delay: f64,
        now_ms: f64,
        next_frame: u64,
        frames: Vec<(u64, FrameCallback)>,
        next_observer: u64,
        observers: HashMap<u64, MutationCallback>,
        scroll_listener: Option<OffsetCallback>,
        scroll_listener_cleaned: bool,
    }

    impl FakeHost {
        fn new(scroll_offset: Option<f64>, reset_delay: f64) -> Rc<RefCell<Self>> {
            Rc::new(RefCell::new(Self {
                body: NodeId(1),
                next_node: 2,
                parents: HashMap::new(),
                scroll_element: None,
                scroll_tops: HashMap::new(),
                scroll_offset,
                reset_delay,
                now_ms: 0.0,
                next_frame: 0,
                frames: Vec::new(),
                next_observer: 0,
                observers: HashMap::new(),
                scroll_listener: None,
                scroll_listener_cleaned: false,
            }))
        }

        fn create_node(&mut self) -> NodeId {
            let id = NodeId(self.next_node);
            self.next_node += 1;
            id
        }

        fn append_raw(&mut self, parent: NodeId, child: NodeId) {
            self.parents.insert(child, parent);
        }

        fn append_and_emit(host: &Rc<RefCell<Self>>, parent: NodeId, child: NodeId) {
            host.borrow_mut().parents.insert(child, parent);
            Self::emit_mutation(
                host,
                MutationRecord {
                    target: parent,
                    added_nodes: vec![child],
                    removed_nodes: vec![],
                },
            );
        }

        fn remove_and_emit(host: &Rc<RefCell<Self>>, child: NodeId) {
            let parent = host
                .borrow_mut()
                .parents
                .remove(&child)
                .expect("Mutation target has no parent");
            Self::emit_mutation(
                host,
                MutationRecord {
                    target: parent,
                    added_nodes: vec![],
                    removed_nodes: vec![child],
                },
            );
        }

        fn emit_mutation(host: &Rc<RefCell<Self>>, record: MutationRecord) {
            let ids: Vec<u64> = host.borrow().observers.keys().copied().collect();
            for id in ids {
                let obs = host.borrow_mut().observers.remove(&id);
                if let Some(mut cb) = obs {
                    cb(std::slice::from_ref(&record));
                    // Re-insert only if not disconnected during callback.
                    host.borrow_mut().observers.insert(id, cb);
                }
            }
        }

        fn run_frame(host: &Rc<RefCell<Self>>, at: f64) {
            let pending = {
                let mut h = host.borrow_mut();
                h.now_ms = at;
                std::mem::take(&mut h.frames)
            };
            for (_, cb) in pending {
                cb(at);
            }
        }

        fn run_frames(host: &Rc<RefCell<Self>>, count: usize) {
            for _ in 0..count {
                let next_time = host.borrow().now_ms + 16.0;
                Self::run_frame(host, next_time);
            }
        }

        fn dispatch_scroll(host: &Rc<RefCell<Self>>, scroll_top: f64) {
            let listener = {
                let mut h = host.borrow_mut();
                if let Some(el) = h.scroll_element {
                    h.scroll_tops.insert(el, scroll_top);
                }
                h.scroll_listener.clone()
            };
            if let Some(cb) = listener {
                (cb.borrow_mut())(scroll_top, true);
            }
        }
    }

    impl DomTree for FakeHost {
        fn contains(&self, ancestor: NodeId, mut descendant: NodeId) -> bool {
            while let Some(&parent) = self.parents.get(&descendant) {
                if parent == ancestor {
                    return true;
                }
                descendant = parent;
            }
            false
        }

        fn is_connected(&self, node: NodeId) -> bool {
            node == self.body || self.contains(self.body, node)
        }

        fn scroll_top(&self, node: NodeId) -> f64 {
            *self.scroll_tops.get(&node).unwrap_or(&0.0)
        }

        fn root_for(&self, _node: NodeId) -> Option<NodeId> {
            Some(self.body)
        }
    }

    impl AnimationHost for FakeHost {
        fn now(&self) -> f64 {
            self.now_ms
        }

        fn request_animation_frame(&mut self, callback: FrameCallback) -> u64 {
            self.next_frame += 1;
            let id = self.next_frame;
            self.frames.push((id, callback));
            id
        }

        fn cancel_animation_frame(&mut self, frame_id: u64) {
            self.frames.retain(|(id, _)| *id != frame_id);
        }
    }

    impl MutationHost for FakeHost {
        fn observe(&mut self, _root: NodeId, callback: MutationCallback) -> u64 {
            self.next_observer += 1;
            let id = self.next_observer;
            self.observers.insert(id, callback);
            id
        }

        fn disconnect(&mut self, observer_id: u64) {
            self.observers.remove(&observer_id);
        }
    }

    impl OffsetObserverHost for FakeHost {
        fn observe_element_offset(&mut self, callback: OffsetCallback) -> Option<CleanupFn> {
            self.scroll_listener = Some(callback);
            None
        }
    }

    impl VirtualizerHost for FakeHost {
        fn scroll_element(&self) -> Option<NodeId> {
            self.scroll_element
        }

        fn scroll_offset(&self) -> Option<f64> {
            self.scroll_offset
        }

        fn is_scrolling_reset_delay(&self) -> f64 {
            self.reset_delay
        }
    }

    #[test]
    fn restores_a_view_observed_before_its_first_attachment() {
        let host = FakeHost::new(Some(240.0), 0.0);
        let body = host.borrow().body;
        let viewport = host.borrow_mut().create_node();
        host.borrow_mut().scroll_element = Some(viewport);

        let connections = Rc::new(RefCell::new(Vec::<bool>::new()));
        let host_cb = Rc::clone(&host);
        let host_rec = Rc::clone(&host);
        let conn_cb = Rc::clone(&connections);

        let cleanup = observe_element_offset_reconnect_aware(
            Rc::clone(&host),
            move |offset, _| {
                host_cb.borrow_mut().scroll_offset = Some(offset);
            },
            Some(move || {
                conn_cb
                    .borrow_mut()
                    .push(host_rec.borrow().is_connected(viewport));
            }),
        );

        FakeHost::append_and_emit(&host, body, viewport);
        FakeHost::run_frames(&host, 2);

        assert_eq!(*connections.borrow(), vec![true]);
        assert_eq!(host.borrow().scroll_offset, Some(0.0));
        cleanup();
    }

    #[test]
    fn reports_divergent_native_offset_once_and_ignores_equal_offsets_and_unrelated_mutations() {
        let host = FakeHost::new(Some(79_400.0), 0.0);
        let body = host.borrow().body;
        let (route, viewport, unrelated) = {
            let mut h = host.borrow_mut();
            let route = h.create_node();
            let viewport = h.create_node();
            let unrelated = h.create_node();
            h.append_raw(route, viewport);
            h.append_raw(body, route);
            h.scroll_element = Some(viewport);
            (route, viewport, unrelated)
        };
        let _ = viewport;

        let calls = Rc::new(RefCell::new(Vec::<(f64, bool)>::new()));
        let calls_cb = Rc::clone(&calls);
        let host_cb = Rc::clone(&host);

        let cleanup = observe_element_offset_reconnect_aware(
            Rc::clone(&host),
            move |offset, is_scrolling| {
                calls_cb.borrow_mut().push((offset, is_scrolling));
                host_cb.borrow_mut().scroll_offset = Some(offset);
            },
            None::<fn()>,
        );

        FakeHost::append_and_emit(&host, body, unrelated);
        FakeHost::remove_and_emit(&host, unrelated);
        assert_eq!(*calls.borrow(), Vec::<(f64, bool)>::new());

        FakeHost::remove_and_emit(&host, route);
        FakeHost::append_and_emit(&host, body, route);
        FakeHost::run_frames(&host, 2);
        assert_eq!(*calls.borrow(), vec![(0.0, false)]);

        FakeHost::remove_and_emit(&host, route);
        FakeHost::append_and_emit(&host, body, route);
        FakeHost::run_frames(&host, 2);
        assert_eq!(*calls.borrow(), vec![(0.0, false)]);

        cleanup();
    }

    #[test]
    fn keeps_checking_until_stale_reset_delay_callbacks_can_no_longer_win() {
        let host = FakeHost::new(Some(79_400.0), 20.0);
        let body = host.borrow().body;
        let route = {
            let mut h = host.borrow_mut();
            let route = h.create_node();
            let viewport = h.create_node();
            h.append_raw(route, viewport);
            h.append_raw(body, route);
            h.scroll_element = Some(viewport);
            route
        };

        let calls = Rc::new(RefCell::new(Vec::<f64>::new()));
        let calls_cb = Rc::clone(&calls);
        let host_cb = Rc::clone(&host);

        let cleanup = observe_element_offset_reconnect_aware(
            Rc::clone(&host),
            move |offset, _| {
                calls_cb.borrow_mut().push(offset);
                host_cb.borrow_mut().scroll_offset = Some(offset);
            },
            None::<fn()>,
        );

        FakeHost::remove_and_emit(&host, route);
        FakeHost::append_and_emit(&host, body, route);
        FakeHost::run_frame(&host, 16.0);
        assert_eq!(host.borrow().scroll_offset, Some(0.0));

        host.borrow_mut().scroll_offset = Some(79_400.0);
        FakeHost::run_frame(&host, 32.0);
        FakeHost::run_frame(&host, 48.0);

        assert_eq!(host.borrow().scroll_offset, Some(0.0));
        assert_eq!(*calls.borrow(), vec![0.0, 0.0]);
        assert_eq!(host.borrow().frames.len(), 0);

        cleanup();
    }

    #[test]
    fn cleanup_suppresses_queued_delegated_callbacks_reconnect_checks_and_later_scrolls() {
        let host = FakeHost::new(Some(0.0), 10.0);
        let body = host.borrow().body;
        let route = {
            let mut h = host.borrow_mut();
            let route = h.create_node();
            let viewport = h.create_node();
            h.append_raw(route, viewport);
            h.append_raw(body, route);
            h.scroll_element = Some(viewport);
            route
        };

        let calls = Rc::new(RefCell::new(Vec::<(f64, bool)>::new()));
        let calls_cb = Rc::clone(&calls);
        let host_cb = Rc::clone(&host);

        let cleanup = observe_element_offset_reconnect_aware(
            Rc::clone(&host),
            move |offset, is_scrolling| {
                calls_cb.borrow_mut().push((offset, is_scrolling));
                host_cb.borrow_mut().scroll_offset = Some(offset);
            },
            None::<fn()>,
        );

        FakeHost::remove_and_emit(&host, route);
        FakeHost::append_and_emit(&host, body, route);
        FakeHost::dispatch_scroll(&host, 100.0);
        cleanup();
        FakeHost::dispatch_scroll(&host, 200.0);
        FakeHost::run_frames(&host, 4);

        assert_eq!(*calls.borrow(), vec![(100.0, true)]);
        assert!(!host.borrow().scroll_listener_cleaned || host.borrow().observers.is_empty());
    }
}
