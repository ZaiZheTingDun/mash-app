//! Preserve recovery information across user-facing setup error messages.

#[derive(Debug)]
pub(super) struct SetupError {
    message: String,
    rollback: Rollback,
}

#[derive(Debug)]
enum Rollback {
    NotAttempted,
    Restored,
    Unconfirmed { backup: Option<String> },
}

impl SetupError {
    pub(super) fn configuration(error: String, restored: bool, backup: String) -> Self {
        if restored {
            Self {
                message: format!("{error}，已恢复原配置"),
                rollback: Rollback::Restored,
            }
        } else {
            Self {
                message: format!("{error}；未能确认回滚，请检查 Reqable 配置，备份位置：{backup}"),
                rollback: Rollback::Unconfirmed {
                    backup: Some(backup),
                },
            }
        }
    }

    /// The external script reports recovery in stderr. Interpret its protocol
    /// here, before adding any Rust context. Even truncated output can carry
    /// the warning without a complete backup path.
    pub(super) fn certificate_script(output: String) -> Self {
        let rollback = match output.split_once("未能确认回滚") {
            Some((_, detail)) => {
                let backup = detail
                    .strip_prefix("，保留备份：")
                    .and_then(|value| value.split_once('；'))
                    .map(|(path, _)| path.to_owned());
                Rollback::Unconfirmed { backup }
            }
            None => Rollback::NotAttempted,
        };
        Self {
            message: format!("安装系统证书失败：{output}"),
            rollback,
        }
    }

    pub(super) fn with_context(mut self, context: &str) -> Self {
        self.message = format!("{context}：{}", self.message);
        self
    }

    pub(super) fn into_message(self) -> String {
        self.message
    }

    pub(super) fn stop_warning(&self) -> Option<String> {
        let Rollback::Unconfirmed { backup } = &self.rollback else {
            return None;
        };
        let mut warning = format!("停止环境配置时回滚未完成：{}", self.message);
        // Keep the path even when a caller has replaced the displayed summary.
        if let Some(path) = backup.as_deref().filter(|path| !warning.contains(path)) {
            warning.push_str(&format!("，备份位置：{path}"));
        }
        Some(warning)
    }
}

impl From<String> for SetupError {
    fn from(message: String) -> Self {
        Self {
            message,
            rollback: Rollback::NotAttempted,
        }
    }
}

impl From<&str> for SetupError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_keeps_unconfirmed_recovery_and_backup_after_rewording() {
        for mut failure in [
            SetupError::configuration("写入失败".into(), false, "/backup/file".into()),
            SetupError::certificate_script(
                "证书安装失败，未能确认回滚，保留备份：/backup/file；请重启设备后重试".into(),
            ),
        ] {
            failure.message = "设备工作未完成".into();
            let failure = failure.with_context("准备步骤已中断");
            let warning = failure
                .stop_warning()
                .expect("recovery guidance is required");
            assert!(warning.contains("回滚未完成"));
            assert!(warning.contains("/backup/file"));
        }
    }

    #[test]
    fn descriptions_do_not_turn_regular_or_restored_failures_into_recovery_warnings() {
        for failure in [
            SetupError::from("普通错误"),
            SetupError::configuration("写入失败".into(), true, "/backup/file".into()),
            SetupError::certificate_script("证书安装失败".into()),
        ] {
            assert!(failure
                .with_context("未能确认回滚")
                .stop_warning()
                .is_none());
        }
    }

    #[test]
    fn truncated_script_warning_still_reaches_the_cancellation_log() {
        let failure = SetupError::certificate_script("证书安装失败，未能确认回滚".into());
        assert_eq!(
            failure.stop_warning().unwrap(),
            "停止环境配置时回滚未完成：安装系统证书失败：证书安装失败，未能确认回滚"
        );
    }
}
