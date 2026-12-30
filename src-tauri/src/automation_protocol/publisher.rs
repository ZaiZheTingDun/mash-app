use super::*;
use std::ops::Deref;
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Debug)]
struct Publication {
    latest: Mutex<ControlSnapshotDto>,
    changed: mpsc::Sender<()>,
}

impl Publication {
    fn commit(&self, current: &mut ControlSnapshotDto, active: Option<ActiveControl>) {
        if current.active != active {
            current.active = active;
            current.revision += 1;
            let _ = self.changed.try_send(());
        }
    }
}

/// No handle, lease or profile is retained by the publication.
pub(crate) struct ControlPublisher {
    publication: Arc<Publication>,
    receiver: Mutex<Option<mpsc::Receiver<()>>>,
}

impl Default for ControlPublisher {
    fn default() -> Self {
        let (changed, receiver) = mpsc::channel(1);
        Self {
            publication: Arc::new(Publication {
                latest: Mutex::default(),
                changed,
            }),
            receiver: Mutex::new(Some(receiver)),
        }
    }
}

impl ControlPublisher {
    pub(crate) fn take_receiver(&self) -> Option<mpsc::Receiver<()>> {
        self.receiver.lock().unwrap().take()
    }

    pub(crate) fn notify_change(&self) {
        let _ = self.publication.changed.try_send(());
    }

    /// Last projection, used only to locate the mode. IPC always resamples it.
    pub(crate) fn snapshot(&self) -> ControlSnapshotDto {
        self.publication.latest.lock().unwrap().clone()
    }

    pub(crate) fn bind(
        &self,
        kind: AutomationKind,
        control: AutomationControl,
    ) -> RegisteredControl {
        let registration = self.register(kind, Uuid::new_v4(), &control);
        RegisteredControl {
            registration,
            control,
        }
    }

    /// Called under the mode lock, after preflight and before spawning the worker.
    pub(crate) fn register(
        &self,
        kind: AutomationKind,
        id: Uuid,
        control: &AutomationControl,
    ) -> Registration {
        let mut current = self.publication.latest.lock().unwrap();
        control.observe_changes(self.publication.changed.downgrade());
        let state = control.snapshot();
        self.publication.commit(
            &mut current,
            Some(ActiveControl {
                kind,
                run_id: id.to_string(),
                phase: Lifecycle::Starting.phase(state.phase),
                manual_pause: state.manual_pause,
                device: state.device,
            }),
        );
        Registration {
            publication: Arc::downgrade(&self.publication),
            kind,
            id,
        }
    }

    /// Lock order: mode, business state, publication, signal, control state.
    /// The mode and generation must still match after taking those first locks.
    pub(crate) fn sample(
        &self,
        target: &ActiveControl,
        id: Uuid,
        lifecycle: Lifecycle,
        control: &AutomationControl,
        paused: Option<bool>,
    ) -> Result<ControlSnapshotDto, ErrorCode> {
        let mut latest = self.publication.latest.lock().unwrap();
        let mut active = latest.active.clone().ok_or(ErrorCode::NoActiveRun)?;
        if active.kind != target.kind
            || active.run_id != target.run_id
            || active.run_id != id.to_string()
        {
            return Err(ErrorCode::RunMismatch);
        }
        if let Some(paused) = paused {
            lifecycle.set_paused(control, paused)?;
        }
        active.update(lifecycle, control.snapshot());
        self.publication.commit(&mut latest, Some(active));
        Ok(latest.clone())
    }
}

/// A battle's registration belongs to its execution, never the retained history handle.
#[derive(Debug)]
pub(crate) struct Registration {
    publication: Weak<Publication>,
    kind: AutomationKind,
    id: Uuid,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let Some(publication) = self.publication.upgrade() else {
            return;
        };
        let mut latest = publication.latest.lock().unwrap();
        if latest
            .active
            .as_ref()
            .is_some_and(|active| active.kind == self.kind && active.run_id == self.id.to_string())
        {
            publication.commit(&mut latest, None);
        }
    }
}

/// Other modes remove the control itself on every terminal path.
#[derive(Debug)]
pub(crate) struct RegisteredControl {
    registration: Registration,
    pub(crate) control: AutomationControl,
}

impl RegisteredControl {
    pub(crate) fn id(&self) -> Uuid {
        self.registration.id
    }
}

impl Deref for RegisteredControl {
    type Target = AutomationControl;

    fn deref(&self) -> &Self::Target {
        &self.control
    }
}
