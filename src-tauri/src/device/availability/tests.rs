use super::*;
use crate::device::{mumu, ConnectedDevice};
use std::collections::VecDeque;
use std::sync::{mpsc, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Default)]
struct State {
    current: Option<bool>,
    listener: Option<Report>,
    pending: VecDeque<Option<bool>>,
    subscriptions: usize,
    releases: usize,
    on_unsubscribe: Option<Box<dyn FnOnce() + Send>>,
}

/// One connection with a single subscriber. Clones drive the same connection.
#[derive(Clone)]
pub(crate) struct TestSource {
    state: Arc<Mutex<State>>,
    fail: bool,
}

impl TestSource {
    pub(crate) fn new(initial: Option<bool>) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                current: initial,
                ..State::default()
            })),
            fail: false,
        }
    }

    pub(crate) fn failing() -> Self {
        Self {
            fail: true,
            ..Self::new(None)
        }
    }

    pub(crate) fn availability(&self) -> Availability<'_> {
        Availability::Observable(self)
    }

    pub(crate) fn counts(&self) -> (usize, usize) {
        let state = self.state.lock().unwrap();
        (state.subscriptions, state.releases)
    }

    pub(crate) fn callback(&self) -> Report {
        self.state.lock().unwrap().listener.clone().unwrap()
    }

    pub(crate) fn on_unsubscribe(&self, callback: impl FnOnce() + Send + 'static) {
        self.state.lock().unwrap().on_unsubscribe = Some(Box::new(callback));
    }

    pub(crate) fn report(&self, value: Option<bool>) {
        let mut state = self.state.lock().unwrap();
        state.current = value;
        if state.listener.is_some() {
            self.enqueue(state, value);
        }
    }

    fn enqueue<'a>(&'a self, mut state: MutexGuard<'a, State>, value: Option<bool>) {
        // The sender of the first observation drains the queue. Leave the
        // in-flight item at the front while other senders append behind it.
        state.pending.push_back(value);
        if state.pending.len() > 1 {
            return;
        }
        let generation = state.subscriptions;
        let report = state.listener.clone().unwrap();
        while let Some(&next) = state.pending.front() {
            drop(state);
            report(next);
            state = self.state.lock().unwrap();
            if generation != state.subscriptions {
                return;
            }
            state.pending.pop_front();
        }
    }
}

impl Source for TestSource {
    fn subscribe(&self, report: Report) -> Result<Subscription, String> {
        if self.fail {
            return Err("unavailable observation source".into());
        }
        let mut state = self.state.lock().unwrap();
        assert!(state.listener.is_none(), "duplicate device subscription");
        state.subscriptions += 1;
        state.listener = Some(report);
        let initial = state.current;
        self.enqueue(state, initial);

        let shared = self.state.clone();
        Ok(Subscription::new(move || {
            let on_unsubscribe = {
                let mut state = shared.lock().unwrap();
                state.listener = None;
                state.pending.clear();
                state.releases += 1;
                state.on_unsubscribe.take()
            };
            if let Some(callback) = on_unsubscribe {
                callback();
            }
        }))
    }
}

#[test]
fn native_connection_needs_no_availability_monitor() {
    assert!(matches!(
        mumu::game_binding().automation_availability(),
        Availability::AlwaysAvailable
    ));
}

#[test]
fn changes_during_initial_delivery_follow_it_in_order() {
    const LIMIT: Duration = Duration::from_secs(5);
    let source = TestSource::new(None);
    source.report(Some(true));
    let device = source.clone();
    let (observed, values) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let wait = Mutex::new(Some(wait));
    let (ready, subscription) = mpsc::channel();
    std::thread::spawn(move || {
        let guard = device
            .subscribe(Arc::new(move |value| {
                observed.send(value).unwrap();
                if let Some(wait) = wait.lock().unwrap().take() {
                    wait.recv_timeout(LIMIT).unwrap();
                }
            }))
            .unwrap();
        ready.send(guard).unwrap();
    });

    assert_eq!(values.recv_timeout(LIMIT).unwrap(), Some(true));
    source.report(Some(false));
    source.report(None);
    source.report(Some(true));
    assert!(values.try_recv().is_err());
    release.send(()).unwrap();
    let guard = subscription.recv_timeout(LIMIT).unwrap();
    assert_eq!(
        values.try_iter().collect::<Vec<_>>(),
        [Some(false), None, Some(true)]
    );
    drop(guard);
    source.report(Some(false));
    assert!(values.try_recv().is_err());
    assert_eq!(source.counts(), (1, 1));
}
