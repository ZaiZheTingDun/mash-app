use crate::paths::profile_data_dir;
use crate::storage::{read_json_or_default, write_json_atomic};
use crate::ProfileApp;
use std::path::Path;

const SETTINGS_LABEL: &str = "奖池抽取位置";
const SETTINGS_FILE: &str = "lottery-draw-position.json";

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct LotteryDrawPosition {
    pub(super) x: f64,
    pub(super) y: f64,
}

impl LotteryDrawPosition {
    fn validate(self) -> Result<Self, String> {
        if (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y) {
            Ok(self)
        } else {
            Err("抽取位置超出游戏画面范围".into())
        }
    }
}

fn read_position(root: &Path) -> Result<Option<LotteryDrawPosition>, String> {
    let point: Option<LotteryDrawPosition> =
        read_json_or_default(&root.join(SETTINGS_FILE), SETTINGS_LABEL)?;
    point.map(LotteryDrawPosition::validate).transpose()
}

fn write_position(root: &Path, point: LotteryDrawPosition) -> Result<LotteryDrawPosition, String> {
    let point = point.validate()?;
    write_json_atomic(&root.join(SETTINGS_FILE), &point, SETTINGS_LABEL)?;
    Ok(point)
}

#[tauri::command]
pub(crate) fn get_lottery_draw_position(
    app: ProfileApp,
) -> Result<Option<LotteryDrawPosition>, String> {
    read_position(&profile_data_dir(&app))
}

#[tauri::command]
pub(crate) fn save_lottery_draw_position(
    app: ProfileApp,
    point: LotteryDrawPosition,
) -> Result<LotteryDrawPosition, String> {
    write_position(&profile_data_dir(&app), point)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: LotteryDrawPosition = LotteryDrawPosition { x: 0.25, y: 0.5 };
    const SECOND: LotteryDrawPosition = LotteryDrawPosition { x: 0.75, y: 0.25 };

    #[test]
    fn saved_position_is_reloaded_and_replaced_only_for_its_account() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        assert_eq!(read_position(&first).unwrap(), None);
        write_position(&first, FIRST).unwrap();
        assert_eq!(read_position(&first).unwrap(), Some(FIRST));
        assert_eq!(read_position(&second).unwrap(), None);
        write_position(&second, FIRST).unwrap();
        write_position(&first, SECOND).unwrap();
        assert_eq!(read_position(&first).unwrap(), Some(SECOND));
        assert_eq!(read_position(&second).unwrap(), Some(FIRST));
    }

    #[test]
    fn invalid_position_keeps_the_saved_position() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write_position(root, FIRST).unwrap();
        for point in [
            LotteryDrawPosition { x: -0.01, y: 0.5 },
            LotteryDrawPosition { x: 0.5, y: 1.01 },
            LotteryDrawPosition {
                x: f64::NAN,
                y: 0.5,
            },
        ] {
            assert!(write_position(root, point).is_err());
            assert_eq!(read_position(root).unwrap(), Some(FIRST));
        }
    }

    #[cfg(unix)]
    #[test]
    fn disk_write_failure_keeps_the_saved_position() {
        use std::{fs, os::unix::fs::PermissionsExt};

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write_position(root, FIRST).unwrap();
        let original = fs::metadata(root).unwrap().permissions();
        fs::set_permissions(root, fs::Permissions::from_mode(0o500)).unwrap();
        let result = write_position(root, SECOND);
        fs::set_permissions(root, original).unwrap();
        assert!(result.is_err());
        assert_eq!(read_position(root).unwrap(), Some(FIRST));
    }
}
