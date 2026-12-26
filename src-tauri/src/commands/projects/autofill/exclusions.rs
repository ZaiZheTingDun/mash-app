//! Callers hold the profile's project lock across reads, edits and application.
use super::*;

const LABEL: &str = "补全排除名单";

fn path(root: &Path) -> PathBuf {
    root.join("team_autofill_exclusions.json")
}

type Lists = HashMap<Server, BTreeSet<u32>>;

pub(super) fn read(root: &Path, server: Server) -> Result<BTreeSet<u32>, String> {
    let mut lists: Lists = read_json_or_default(&path(root), LABEL)?;
    Ok(lists.remove(&server).unwrap_or_default())
}

pub(super) fn set(
    root: &Path,
    server: Server,
    servant_id: u32,
    excluded: bool,
) -> Result<(), String> {
    update(root, server, servant_id, excluded, |lists| {
        write_json_atomic(&path(root), lists, LABEL)
    })
}

fn update(
    root: &Path,
    server: Server,
    servant_id: u32,
    excluded: bool,
    save: impl FnOnce(&Lists) -> Result<(), String>,
) -> Result<(), String> {
    let mut lists: Lists = read_json_or_default(&path(root), LABEL)?;
    let list = lists.entry(server).or_default();
    let changed = if excluded {
        list.insert(servant_id)
    } else {
        list.remove(&servant_id)
    };
    if changed {
        save(&lists)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_are_profile_and_server_scoped_and_survive_reopening() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let root = a.path();
        assert!(read(root, Server::Cn).unwrap().is_empty());
        set(root, Server::Cn, 2, true).unwrap();
        set(root, Server::Cn, 2, true).unwrap();
        set(root, Server::Jp, 3, true).unwrap();
        assert_eq!(read(root, Server::Cn).unwrap(), BTreeSet::from([2]));
        assert!(read(b.path(), Server::Cn).unwrap().is_empty());
        set(root, Server::Cn, 2, false).unwrap();
        assert!(read(root, Server::Cn).unwrap().is_empty());
        assert_eq!(read(root, Server::Jp).unwrap(), BTreeSet::from([3]));
    }

    #[test]
    fn failed_writes_or_reads_never_replace_the_confirmed_file() {
        let a = tempfile::tempdir().unwrap();
        let root = a.path();
        set(root, Server::Cn, 7, true).unwrap();
        assert!(update(root, Server::Cn, 7, false, |_| Err("写入失败".into())).is_err());
        assert_eq!(read(root, Server::Cn).unwrap(), BTreeSet::from([7]));
        std::fs::write(path(root), "broken").unwrap();
        assert!(read(root, Server::Cn).is_err());
        assert!(set(root, Server::Jp, 5, true).is_err());
        assert_eq!(std::fs::read_to_string(path(root)).unwrap(), "broken");
    }
}
