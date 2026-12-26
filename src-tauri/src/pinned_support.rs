//! Confirmed pins outlive account windows but never leave this process.
//! Runners take an immutable snapshot. The project still owns all combat rules.
use crate::{ProfileApp, Server};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::Manager;
use uuid::Uuid;

pub(crate) struct PinnedSupport {
    /// The chosen row as shown at capture time. Only sent on explicit inspection.
    pub(crate) preview_png: String,
    pub(crate) reference: serde_json::Value,
    pub(crate) master_name: String,
    pub(crate) servant_name: String,
    pub(crate) avatar_png: String,
    pub(crate) servant_id: Option<u32>,
    pub(crate) variant_key: Option<String>,
}

#[derive(Default)]
pub(crate) struct PinnedSupports(Mutex<HashMap<(Uuid, String), Arc<PinnedSupport>>>);

impl PinnedSupports {
    pub(crate) fn get(
        &self,
        profile: Uuid,
        project: &str,
        server: Server,
    ) -> Option<Arc<PinnedSupport>> {
        if server != Server::Cn {
            return None;
        }
        self.0
            .lock()
            .unwrap()
            .get(&(profile, project.to_owned()))
            .cloned()
    }

    pub(crate) fn replace(&self, profile: Uuid, project: String, target: Arc<PinnedSupport>) {
        self.0.lock().unwrap().insert((profile, project), target);
    }

    pub(crate) fn remove(&self, profile: Uuid, project: String) {
        self.0.lock().unwrap().remove(&(profile, project));
    }
}

pub(crate) fn for_battle(
    app: &ProfileApp,
    project_id: &str,
    server: Server,
) -> Option<Arc<PinnedSupport>> {
    app.global()
        .state::<PinnedSupports>()
        .get(app.id(), project_id, server)
}

#[cfg(test)]
pub(crate) fn test_target() -> Arc<PinnedSupport> {
    Arc::new(PinnedSupport {
        preview_png: "original-row".into(),
        reference: serde_json::json!({"masterPng":"secret-pixels"}),
        master_name: "测试御主".into(),
        servant_name: "梅林".into(),
        avatar_png: "avatar".into(),
        servant_id: Some(150),
        variant_key: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_follow_stable_ids_and_only_replacement_changes_the_snapshot() {
        let pins = PinnedSupports::default();
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let targets = [test_target(), test_target(), test_target()];
        for ((profile, project), target) in [(a, "1"), (a, "2"), (b, "1")].into_iter().zip(&targets)
        {
            pins.replace(profile, project.into(), target.clone());
        }
        let running = pins.get(a, "1", Server::Cn).unwrap();
        let new = test_target();
        pins.replace(a, "1".into(), new.clone());
        assert!(Arc::ptr_eq(&running, &targets[0]));
        assert!(Arc::ptr_eq(&pins.get(a, "1", Server::Cn).unwrap(), &new));
        pins.remove(a, "1".into());
        assert!(pins.get(a, "1", Server::Cn).is_none());
        assert!(Arc::ptr_eq(
            &pins.get(a, "2", Server::Cn).unwrap(),
            &targets[1]
        ));
        assert!(Arc::ptr_eq(
            &pins.get(b, "1", Server::Cn).unwrap(),
            &targets[2]
        ));
    }

    #[test]
    fn visibility_follows_committed_server_and_process_lifetime() {
        let process = PinnedSupports::default();
        let id = Uuid::new_v4();
        let target = test_target();
        process.replace(id, "team".into(), target.clone());
        for server in [Server::Cn, Server::Jp, Server::Tw, Server::Cn] {
            let reopened_id = Uuid::parse_str(&id.to_string()).unwrap();
            let pin = process.get(reopened_id, "team", server);
            assert_eq!(pin.is_some(), server == Server::Cn);
            if let Some(pin) = pin {
                assert!(Arc::ptr_eq(&pin, &target));
            }
        }
        assert!(PinnedSupports::default()
            .get(id, "team", Server::Cn)
            .is_none());
    }
}
