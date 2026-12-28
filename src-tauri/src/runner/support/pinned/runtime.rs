use super::*;

impl Runner {
    pub(in crate::runner::support) fn handle_pinned_support(
        &mut self,
        target: &PinnedSupport,
    ) -> AutomationResult<()> {
        let mut search = Search::new(Instant::now());
        while !self.is_cancelled() {
            self.checkpoint_run_statistics_if_due();
            if self.run.pause.load(Ordering::Relaxed) {
                self.hold_while_paused();
                search.resume_after_manual_pause();
                continue;
            }
            let after = search
                .previous
                .as_ref()
                .map(|f| (f.stream_id.as_str(), f.frame_id));
            let frame = support_phase!(
                "support.match_pinned",
                self.sidecar()
                    .match_pinned_support(&target.reference, after)
            )
            .recoverable()?
            .ok();
            // Drop observations taken across a pause before they can trigger
            // another probe, advance the search or schedule a tap.
            if self.run.pinned_search_interrupted() {
                continue;
            }
            // The focused probe labels non-list pages Unknown. Only leave on a
            // positively identified new page. This preserves the refresh budget
            // through loading frames and avoids consuming global Unknown polls.
            if frame.as_ref().is_some_and(|f| {
                !f.refresh_confirm
                    && !matches!(f.screen.as_str(), "SupportSelect" | "SupportRefreshConfirm")
            }) {
                let detected = self.sidecar().detect(None).recoverable()?;
                if self.run.pinned_search_interrupted() {
                    continue;
                }
                if detected.is_ok_and(|s| !matches!(s, Screen::Unknown | Screen::SupportSelect)) {
                    return Ok(());
                }
            }
            let wait = match search.observe(frame, Instant::now()) {
                Action::Wait if search.phase == Phase::Cooling => SUPPORT_REFRESH_AVAILABLE_POLL,
                Action::Wait => OBSERVE_INTERVAL,
                Action::Select(point) => {
                    if self.tap_support_row(point) {
                        self.search.select();
                        self.emit("SupportSelect", "已选择固定助战");
                        self.run.wait_during_pinned_search(ACTION_DELAY);
                    }
                    return Ok(());
                }
                Action::Scroll => {
                    let anchors: Vec<_> = search
                        .previous
                        .as_ref()
                        .unwrap()
                        .rows
                        .iter()
                        .map(|row| row.anchor)
                        .collect();
                    if !self.scroll_support_list(&anchors) {
                        return Ok(());
                    }
                    support_scroll_redraw_wait(self.touch.timing())
                }
                Action::Notify => {
                    let message = crate::commands::automation::notify_missing_pinned_support(
                        self.app_handle.global(),
                        &target.master_name,
                        &target.servant_name,
                    );
                    self.emit_warn("SupportSelect", &message);
                    OBSERVE_INTERVAL
                }
                Action::Refresh => {
                    if !self.tap_at("SupportSelect", SUPPORT_REFRESH_BUTTON) {
                        return Ok(());
                    }
                    search.refresh_count += 1;
                    self.emit(
                        "SupportSelect",
                        &format!(
                            "继续查找固定助战，刷新列表（{}/{SUPPORT_MAX_REFRESHES}）",
                            search.refresh_count
                        ),
                    );
                    SUPPORT_REFRESH_DIALOG_POLL
                }
                Action::Confirm => {
                    if !self.tap_at("SupportSelect", SUPPORT_REFRESH_CONFIRM_BUTTON) {
                        return Ok(());
                    }
                    SUPPORT_REFRESH_DIALOG_POLL
                }
                Action::Pause(issue) => {
                    self.wait_for_pinned_support(target, issue, search.refresh_count);
                    return Ok(());
                }
            };
            self.run.wait_during_pinned_search(wait);
        }
        Ok(())
    }
}

impl BattleRunHandle {
    fn pinned_search_interrupted(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.pause.load(Ordering::Relaxed)
    }

    pub(super) fn wait_during_pinned_search(&self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while !self.pinned_search_interrupted() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return;
            }
            thread::sleep(remaining.min(OBSERVE_INTERVAL));
        }
    }
}
