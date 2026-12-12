//! Device-facing craft-essence template resolution and row verification.

use super::*;
use crate::commands::catalog::{ce_card_path, pick_ce_card_in};

impl Runner {
    /// Resolve all ordinary-support CE templates. The ordered multi-select
    /// list takes precedence; a legacy single id is used as fallback.
    /// Cached on first call so repeated polls don't restat the filesystem.
    pub(crate) fn resolve_support_ce_templates(&mut self) -> Vec<PathBuf> {
        if let Some(cached) = &self.support_ce_templates {
            return cached.clone();
        }
        let resolved = if self.config.support_grand_mode {
            Vec::new()
        } else {
            ordinary_support_ce_ids(&self.config)
                .into_iter()
                .filter_map(|ce_id| self.resolve_ce_template_path(ce_id))
                .collect()
        };
        self.support_ce_templates = Some(resolved.clone());
        resolved
    }

    pub(crate) fn resolve_support_grand_ce_templates(&mut self) -> [Vec<PathBuf>; 3] {
        if let Some(cached) = &self.support_grand_ce_templates {
            return cached.clone();
        }
        let resolved = std::array::from_fn(|index| {
            grand_support_ce_ids(&self.config, index)
                .into_iter()
                .filter_map(|ce_id| self.resolve_ce_template_path(ce_id))
                .collect()
        });
        self.support_grand_ce_templates = Some(resolved.clone());
        resolved
    }

    pub(crate) fn resolve_ce_template_path(&self, ce_id: u32) -> Option<PathBuf> {
        let dir = self.resources.ce_assets_dir.as_ref()?;
        let path = pick_ce_card_in(dir, ce_id);
        if path.is_none() {
            eprintln!(
                "[runner] support CE template missing: {} (skipping CE filter)",
                ce_card_path(dir, ce_id).display()
            );
        }
        path
    }

    pub(crate) fn support_ce_filter_enabled(&self) -> bool {
        if self.config.support_grand_mode {
            (0..3).any(|index| !grand_support_ce_ids(&self.config, index).is_empty())
        } else {
            !ordinary_support_ce_ids(&self.config).is_empty()
        }
    }

    #[cfg_attr(
        dev,
        tracing::instrument(target = "mash::support", name = "support.verify_ce", skip_all)
    )]
    fn verify_support_ce(
        &mut self,
        check: &SupportCeCheck,
        template: &Path,
    ) -> Result<SupportCeVerificationResult, crate::screen::CvError> {
        check.verify(self.sidecar(), None, template)
    }

    pub(crate) fn support_row_ce_mismatch(
        &mut self,
        row: &SupportRowMatch,
    ) -> AutomationResult<Option<SupportCeMismatch>> {
        let policy = SupportCePolicy::for_run(&self.config);
        if self.config.support_grand_mode {
            let templates = self.resolve_support_grand_ce_templates();
            for (index, slot_templates) in templates.iter().enumerate() {
                let mismatch = support_ce_slot_mismatch(
                    &policy,
                    row,
                    SupportCeSlot::Grand(index),
                    slot_templates,
                    |check, template| self.verify_support_ce(check, template),
                )?;
                if mismatch.is_some() {
                    return Ok(mismatch);
                }
            }
            Ok(None)
        } else {
            let templates = self.resolve_support_ce_templates();
            support_ce_slot_mismatch(
                &policy,
                row,
                SupportCeSlot::Ordinary,
                &templates,
                |check, template| self.verify_support_ce(check, template),
            )
        }
    }
}
