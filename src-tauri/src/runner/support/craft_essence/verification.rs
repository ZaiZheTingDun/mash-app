//! One support CE check uses the same geometry, thresholds and icon rules
//! for a debug screenshot and a live frame. Each caller chooses its settings.
use super::*;
use crate::commands::settings::RecognitionSettings;
use crate::screen::CvError;

pub(crate) struct SupportCePolicy {
    threshold: f64,
    full_gate_threshold: f64,
    mlb_icon_threshold: f64,
    bond_icon_threshold: f64,
    mlb_required: bool,
    grand_mlb_required: [bool; 3],
    grand_bond_mode: String,
}

impl SupportCePolicy {
    pub(crate) fn for_debug(
        settings: &RecognitionSettings,
        mlb_required: Option<bool>,
        grand_mlb_required: Option<[bool; 3]>,
        grand_bond_mode: Option<String>,
    ) -> Self {
        Self {
            threshold: settings.support_ce_threshold,
            full_gate_threshold: settings.support_ce_full_gate_threshold,
            mlb_icon_threshold: settings.support_mlb_icon_threshold,
            bond_icon_threshold: settings.support_bond_icon_threshold,
            mlb_required: mlb_required.unwrap_or(true),
            grand_mlb_required: grand_mlb_required.unwrap_or([true; 3]),
            grand_bond_mode: grand_bond_mode.unwrap_or_else(|| "any".into()),
        }
    }

    pub(crate) fn for_run(config: &RunConfig) -> Self {
        Self {
            threshold: config.support_ce_threshold,
            full_gate_threshold: config.support_ce_full_gate_threshold,
            mlb_icon_threshold: config.support_mlb_icon_threshold,
            bond_icon_threshold: config.support_bond_icon_threshold,
            mlb_required: config.support_craft_essence_mlb_required,
            grand_mlb_required: config.support_grand_craft_essence_mlb_required,
            grand_bond_mode: match config.support_grand_bond_ce_mode {
                SupportGrandBondCeMode::Any => "any".into(),
                SupportGrandBondCeMode::Bond => "bond".into(),
                SupportGrandBondCeMode::BondNp => "bondNp".into(),
            },
        }
    }

    pub(crate) fn check(
        &self,
        row: &SupportRowMatch,
        slot: SupportCeSlot,
    ) -> Option<SupportCeCheck> {
        let (region, mlb_required) = match slot {
            SupportCeSlot::Ordinary => (ce_search_region(row.score_anchor?), self.mlb_required),
            SupportCeSlot::Grand(index) => (
                grand_ce_search_region(row, index)?,
                *self.grand_mlb_required.get(index)?,
            ),
        };
        Some(SupportCeCheck {
            region,
            threshold: self.threshold,
            options: SupportCeVerificationOptions {
                mlb_required,
                // "any" still identifies the bond slot even without a required badge.
                grand_bond_ce_mode: (slot == SupportCeSlot::Grand(1))
                    .then(|| self.grand_bond_mode.clone()),
                full_gate_threshold: self.full_gate_threshold,
                mlb_icon_threshold: self.mlb_icon_threshold,
                bond_icon_threshold: self.bond_icon_threshold,
            },
        })
    }
}

pub(crate) struct SupportCeCheck {
    pub(crate) region: NormRect,
    pub(crate) threshold: f64,
    pub(crate) options: SupportCeVerificationOptions,
}

impl SupportCeCheck {
    pub(crate) fn verify(
        &self,
        client: &mut SidecarClient,
        image: Option<&Path>,
        template: &Path,
    ) -> Result<SupportCeVerificationResult, CvError> {
        client.verify_support_ce(
            image,
            self.region,
            template,
            self.threshold,
            self.options.clone(),
        )
    }

    pub(crate) fn effective_threshold(&self, result: &SupportCeVerificationResult) -> f64 {
        // Bond artwork can use a relaxed threshold. Older sidecars omit it.
        if result.threshold > 0.0 {
            result.threshold
        } else {
            self.threshold
        }
    }
}

/// A live search needs a complete anchor before it may select a row. The
/// debug overlay can still show the estimated Grand regions without one.
pub(crate) fn support_ce_slot_mismatch(
    policy: &SupportCePolicy,
    row: &SupportRowMatch,
    slot: SupportCeSlot,
    templates: &[PathBuf],
    mut verify: impl FnMut(&SupportCeCheck, &Path) -> Result<SupportCeVerificationResult, CvError>,
) -> AutomationResult<Option<SupportCeMismatch>> {
    if templates.is_empty() {
        return Ok(None);
    }
    if row.score_anchor.is_none() && matches!(slot, SupportCeSlot::Grand(_)) {
        return Ok(Some(SupportCeMismatch::reason_only("确认按钮未完整显示")));
    }
    let Some(check) = policy.check(row, slot) else {
        return Ok(Some(SupportCeMismatch::reason_only(match slot {
            SupportCeSlot::Ordinary => "助战编队确认锚点未识别，无法定位礼装".to_string(),
            SupportCeSlot::Grand(index) => format!("冠位礼装 {} 区域无效", index + 1),
        })));
    };
    support_ce_candidates(slot, templates, |template, label| {
        let result = match verify(&check, template).recoverable()? {
            Ok(result) => result,
            Err(error) => {
                eprintln!("[runner] support CE verify failed (treating as skip): {error}");
                return Ok(Some(CeCandidateMismatch::verification_failed()));
            }
        };
        let threshold = check.effective_threshold(&result);
        eprintln!(
            "[runner] {label} verify: score={:.3} threshold={threshold:.2} -> {}",
            result.score,
            if result.passed { "PASS" } else { "skip" },
        );
        if !result.artwork_checks.is_empty() {
            eprintln!(
                "[runner] {label} variants: {}",
                format_ce_artwork_checks(&result.artwork_checks),
            );
        }
        for icon in &result.icon_checks {
            eprintln!(
                "[runner] {label} {} icon: score={:.3} threshold={:.2} -> {}",
                icon.kind,
                icon.score,
                icon.threshold,
                if icon.passed { "PASS" } else { "skip" },
            );
        }
        Ok(mismatch_from_ce_result(&result, threshold))
    })
}
