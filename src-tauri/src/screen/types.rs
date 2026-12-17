use std::str::FromStr;

// ---------------------------------------------------------------------------
// Core geometry types (normalized 0.0..1.0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn to_physical(&self, width: u32, height: u32) -> (u32, u32) {
        (
            (self.x * width as f64) as u32,
            (self.y * height as f64) as u32,
        )
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct NormRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportCeVerificationOptions {
    #[serde(default)]
    pub mlb_required: bool,
    #[serde(default)]
    pub grand_bond_ce_mode: Option<String>,
    #[serde(default = "default_support_ce_full_gate_threshold")]
    pub full_gate_threshold: f64,
    #[serde(default = "default_support_icon_threshold")]
    pub mlb_icon_threshold: f64,
    #[serde(default = "default_support_icon_threshold")]
    pub bond_icon_threshold: f64,
}

fn default_support_icon_threshold() -> f64 {
    crate::commands::settings::SUPPORT_ICON_THRESHOLD_DEFAULT
}

fn default_support_ce_full_gate_threshold() -> f64 {
    crate::commands::settings::SUPPORT_CE_FULL_GATE_THRESHOLD_DEFAULT
}

impl Default for SupportCeVerificationOptions {
    fn default() -> Self {
        Self {
            mlb_required: false,
            grand_bond_ce_mode: None,
            full_gate_threshold: default_support_ce_full_gate_threshold(),
            mlb_icon_threshold: default_support_icon_threshold(),
            bond_icon_threshold: default_support_icon_threshold(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportCeIconCheck {
    pub kind: String,
    pub template_key: String,
    pub region: NormRect,
    pub score: f64,
    pub passed: bool,
    pub threshold: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportCeArtworkCheck {
    pub variant: String,
    pub region_kind: String,
    pub score: f64,
    pub threshold: f64,
    pub passed: bool,
    pub selected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportCeVerificationResult {
    pub score: f64,
    pub passed: bool,
    /// Threshold the sidecar actually compared `score` against. Equals
    /// the runner's `SUPPORT_CE_THRESHOLD` for normal rows, but is
    /// relaxed (currently to 0.65) for Grand-Saber bond / bondNp slots
    /// because bond-CE artwork matches sit closer to the threshold —
    /// see `BOND_CE_ARTWORK_THRESHOLD` in `sidecar/cv-code/mash_cv/cv.py`.
    /// Surfacing this lets the runner log and the debug overlay display
    /// the threshold that was actually applied instead of the static
    /// `SUPPORT_CE_THRESHOLD`, which would otherwise contradict the
    /// `passed` verdict for bond rows scoring 0.65–0.70.
    #[serde(default)]
    pub threshold: f64,
    #[serde(default)]
    pub full_gate_score: f64,
    #[serde(default = "default_support_ce_full_gate_threshold")]
    pub full_gate_threshold: f64,
    #[serde(default = "default_true")]
    pub full_gate_passed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub icon_checks: Vec<SupportCeIconCheck>,
    #[serde(default)]
    pub artwork_checks: Vec<SupportCeArtworkCheck>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementMatch {
    pub found: bool,
    pub x: f64,
    pub y: f64,
    pub score: f64,
    pub region: Option<NormRect>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionColorStats {
    pub mean_luma: f64,
    pub mean_saturation: f64,
    pub mean_value: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankUpQuestAnchor {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub score: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankUpQuestRow {
    pub candidate_id: String,
    pub region: NormRect,
    #[serde(default)]
    pub rank_up_anchor: Option<RankUpQuestAnchor>,
    pub cost_anchor: RankUpQuestAnchor,
    pub signature_regions: Vec<NormRect>,
    pub actionable: bool,
    pub anchor_score: f64,
    pub mean_luma: f64,
    pub mean_saturation: f64,
    pub mean_value: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankUpQuestDiagnostics {
    pub rank_up_anchor_count: u32,
    pub cost_anchor_count: u32,
    pub paired_row_count: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindRankUpQuestRowsResult {
    #[serde(default)]
    pub rows: Vec<RankUpQuestRow>,
    #[serde(default)]
    pub diagnostics: RankUpQuestDiagnostics,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderChangeSelectionProbe {
    pub selected: bool,
    pub bright_count: u8,
    pub sample_lumas: Vec<f64>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillUseDialogProbe {
    pub found: bool,
    pub score: f64,
    pub mean_luma: f64,
    pub region: Option<NormRect>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemGridAnchor {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub score: f64,
    #[serde(default)]
    pub edge_score: f64,
    #[serde(default)]
    pub gray_score: f64,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub row: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemGridCell {
    pub row: u32,
    pub col: u32,
    pub region: NormRect,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantGridFaceMatch {
    pub template: String,
    pub template_path: String,
    #[serde(default)]
    pub row: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
    pub found: bool,
    pub score: f64,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub region: Option<NormRect>,
    #[serde(default)]
    pub error: Option<String>,
    /// Debug-only per-cell match duration in milliseconds.
    #[serde(default)]
    pub elapsed_ms: Option<f64>,
}

pub type ServantGridAnchor = ItemGridAnchor;
pub type ServantGridCell = ItemGridCell;

/// Effective pixel size of a face template after the sidecar scaled it for the
/// frame it was matched against.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSize {
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantGridDiagnostics {
    #[serde(default)]
    pub fail_reason: Option<String>,
    #[serde(default)]
    pub anchor_template_key: String,
    #[serde(default)]
    pub anchor_edge_threshold: f64,
    #[serde(default)]
    pub anchor_gray_threshold: f64,
    #[serde(default)]
    pub face_threshold: f64,
    #[serde(default)]
    pub region: Option<NormRect>,
    #[serde(default)]
    pub anchor_count: u32,
    #[serde(default)]
    pub grid_cell_count: u32,
    #[serde(default)]
    pub visible_cell_count: u32,
    #[serde(default)]
    pub attempts: u32,
    /// `grid` or `direct`; populated by the sidecar.
    #[serde(default)]
    pub match_method: Option<String>,
    #[serde(default)]
    pub direct_search_attempted: bool,
    #[serde(default)]
    pub direct_search_threshold: Option<f64>,
    #[serde(default)]
    pub grid_fail_reason: Option<String>,
    /// Debug-only phase breakdown (`gridMs`/`templateMs`/`matchMs`/...).
    #[serde(default)]
    pub timings: Option<serde_json::Value>,
    /// True when the caller asked the sidecar to skip the grid anchor scan.
    #[serde(default)]
    pub grid_skipped: bool,
    /// True when the sidecar refined a half-scale search at full resolution.
    #[serde(default)]
    pub pyramid: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindEnhancementServantGridResult {
    pub found: bool,
    pub x: f64,
    pub y: f64,
    pub score: f64,
    #[serde(default)]
    pub best: Option<ServantGridFaceMatch>,
    #[serde(default)]
    pub anchors: Vec<ItemGridAnchor>,
    #[serde(default)]
    pub reference_anchor: Option<ItemGridAnchor>,
    #[serde(default)]
    pub grid_cells: Vec<ItemGridCell>,
    #[serde(default)]
    pub matches: Vec<ServantGridFaceMatch>,
    #[serde(default)]
    pub template_size: Option<TemplateSize>,
    pub diagnostics: ServantGridDiagnostics,
}

#[allow(dead_code)]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemGridDiagnostics {
    #[serde(default)]
    pub fail_reason: Option<String>,
    #[serde(default)]
    pub anchor_template_key: String,
    #[serde(default)]
    pub anchor_template_reference_width: Option<f64>,
    #[serde(default)]
    pub anchor_edge_threshold: f64,
    #[serde(default)]
    pub anchor_gray_threshold: f64,
    #[serde(default)]
    pub region: Option<NormRect>,
    #[serde(default)]
    pub anchor_count: u32,
    #[serde(default)]
    pub grid_cell_count: u32,
    #[serde(default)]
    pub attempts: u32,
}

#[allow(dead_code)]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindItemGridResult {
    pub found: bool,
    #[serde(default)]
    pub anchors: Vec<ItemGridAnchor>,
    #[serde(default)]
    pub reference_anchor: Option<ItemGridAnchor>,
    #[serde(default)]
    pub grid_cells: Vec<ItemGridCell>,
    pub diagnostics: ItemGridDiagnostics,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftEssenceGridCell {
    pub row: u32,
    pub col: u32,
    pub region: NormRect,
    #[serde(default)]
    pub level: Option<u32>,
    #[serde(default)]
    pub level_cap: Option<u32>,
    #[serde(default)]
    pub rarity: Option<u8>,
    #[serde(default)]
    pub limit_breaks: Option<u8>,
    pub locked: bool,
    pub lock_score: f64,
    #[serde(default)]
    pub level_text: String,
    #[serde(default)]
    pub level_confidence: f64,
    #[serde(default)]
    pub art_fingerprint: String,
    #[serde(default)]
    pub same_as_target: bool,
    #[serde(default)]
    pub same_as_target_score: f64,
    #[serde(default)]
    pub valid: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftEssenceGridDiagnostics {
    #[serde(default)]
    pub fail_reason: Option<String>,
    #[serde(default)]
    pub anchor_count: u32,
    #[serde(default)]
    pub grid_cell_count: u32,
    #[serde(default)]
    pub visible_cell_count: u32,
    #[serde(default)]
    pub invalid_cell_count: u32,
    #[serde(default)]
    pub lock_template_loaded: bool,
    #[serde(default)]
    pub lock_threshold: f64,
    #[serde(default)]
    pub unlocked_max_score: f64,
    #[serde(default)]
    pub same_target_min_score: f64,
    #[serde(default)]
    pub scrollbar_thumb_y: Option<f64>,
    #[serde(default)]
    pub scrollbar_thumb_top_y: Option<f64>,
    #[serde(default)]
    pub attempts: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadCraftEssenceGridResult {
    pub found: bool,
    #[serde(default)]
    pub cells: Vec<CraftEssenceGridCell>,
    pub diagnostics: CraftEssenceGridDiagnostics,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadCraftEssenceMainTargetResult {
    pub found: bool,
    #[serde(default)]
    pub level: Option<u32>,
    #[serde(default)]
    pub level_cap: Option<u32>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub region: Option<NormRect>,
}

/// Per-digit recognition signal for one crit-percentage slot. Surfaced
/// for the debug UI so an empty / sub-threshold / valid-but-discarded
/// read can be told apart from a genuinely missing crit value.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CritDigitRead {
    /// Best-scoring digit template (0..9) for this slot, or ``None``
    /// when the slot ROI was empty or no template fit at any scale.
    #[serde(default)]
    pub digit: Option<u32>,
    /// Raw TM_CCOEFF_NORMED score of ``digit`` regardless of threshold.
    pub score: f64,
    /// Whether ``digit`` cleared the per-slot acceptance threshold and
    /// contributed to the assembled crit value.
    pub kept: bool,
}

/// One detected command-card slot on the attack screen.
///
/// The five slot bboxes are fixed positions (configured in the Python
/// sidecar's ``DEFAULT_COMMAND_CARD_SLOTS``) and always present in the
/// response. ``suit`` / ``icon_*`` are filled in when at least one suit
/// icon template scores inside the slot. ``servant_id`` / ``ascension``
/// / ``face_score`` are populated only when the caller passes a non-empty
/// candidate list **and** an assets directory containing
/// ``{id}/card_servant_*.png`` files.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandCardMatch {
    pub slot: u32,
    /// Tap point (slot center) in normalized coordinates.
    pub x: f64,
    pub y: f64,
    /// The slot bbox itself.
    pub card_region: NormRect,
    /// Upper-portion of the slot used as the face-template search area.
    pub face_region: NormRect,
    /// Per-digit ROIs (hundreds, tens, ones) where the slot-relative crit
    /// percentage is OCR'd. Each digit is matched inside its own tight
    /// region rather than across a single wide strip — see
    /// ``COMMAND_CARD_CRIT_DIGIT_REGIONS`` in the sidecar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit_digit_regions: Option<Vec<NormRect>>,
    /// Per-slot recognition signal for the crit digits. Surfaced even
    /// when ``crit_chance`` is ``None`` so the debug UI can show why
    /// (which slot fell below threshold or assembled to an invalid
    /// non-multiple-of-10 value).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit_digit_reads: Option<Vec<CritDigitRead>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Suit code: ``"a"`` (Arts), ``"b"`` (Buster), or ``"q"`` (Quick).
    pub suit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_region: Option<NormRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub servant_id: Option<u32>,
    #[serde(default)]
    pub is_support: bool,
    pub is_stunned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ascension: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit_chance: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support_icon_score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support_icon_region: Option<NormRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_code: Option<CommandCodeMatch>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CommandCodeMatch {
    pub id: u32,
    pub score: f64,
    pub region: NormRect,
}

#[derive(serde::Serialize)]
pub(crate) struct CommandCodeTemplates {
    pub(crate) directory: std::path::PathBuf,
    pub(crate) ids: Vec<u32>,
    pub(crate) revision: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommandCardRead {
    pub(crate) cards: Vec<CommandCardMatch>,
    #[serde(default)]
    pub(crate) loaded_command_code_ids: Vec<u32>,
    pub(crate) command_code_error: Option<String>,
}

/// Result of NP-readiness detection for a single Noble Phantasm card slot.
///
/// One record is returned per slot regardless of readiness so callers can
/// render every slot in a debug overlay. ``ready`` is the primary signal;
/// ``edge_frac`` and ``std_bgr`` expose the legacy upper-card measurements so
/// thresholds can be re-tuned from the debug UI without code changes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoblePhantasmMatch {
    pub slot: u32,
    pub card_region: NormRect,
    pub ready: bool,
    pub edge_frac: f64,
    pub std_bgr: f64,
    /// Backward-compatible legacy upper-card threshold.
    #[serde(default)]
    pub edge_threshold: f64,
    /// Legacy upper NP-card detector result. This is exposed for debug /
    /// future configuration only; current readiness is driven by the bottom
    /// gauge glow cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_ready: Option<bool>,
    /// Which detector produced the final ``ready`` flag: ``"glow"`` for the
    /// bottom gauge cap, ``"gaugeDigits"`` for the pre-attack hundreds-slot
    /// detector, or ``"unknown"`` when it could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_source: Option<String>,
    /// Number of visible digits in the bottom NP gauge ROI. Debug-only for
    /// glow-based modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_digit_count: Option<u32>,
    /// Whether the fixed hundreds digit slot contains a valid digit. The
    /// pre-attack gauge mode uses this as its readiness signal because a
    /// visible hundreds digit means the gauge is at least 100%.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_hundreds_visible: Option<bool>,
    /// Hundreds, tens, and ones produced by the trained classifier while
    /// shadow mode is active. ``"未识别"`` keeps an uncertain position
    /// visible in the operation log instead of silently dropping it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_digit_model_labels: Option<Vec<String>>,
    /// Current turn count read from the same Battle frame in shadow mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_count_model_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_sequence_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_sequence_confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_sequence_accepted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_sequence_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_sequence_confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_sequence_accepted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_region: Option<NormRect>,
    /// Probe for the bright NP-charge slot near the right end of the
    /// bottom gauge. Current readiness is driven by this score.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub np_glow_region: Option<NormRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub np_glow_score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub np_glow_ready: Option<bool>,
}

/// One support row whose servant-name and NP-name fragments OCR'd, fuzzy-
/// matched the expected strings, and were paired by vertical proximity.
///
/// Returned by ``SidecarClient::find_supports`` for the support-select
/// screen. The list is scrollable so row positions are dynamic — the
/// detector OCRs the whole list region and synthesizes ``row_region`` from
/// the union of the matched name + NP fragment bboxes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportRowMatch {
    pub row_region: NormRect,
    pub tap: Point,
    pub name_text: String,
    pub name_score: f64,
    #[serde(default)]
    pub name_matched_name: Option<String>,
    pub name_region: NormRect,
    pub np_text: String,
    pub np_score: f64,
    pub np_region: NormRect,
    /// Optional right-side "助战编队确认" button bbox. Runners use it
    /// to project row-relative regions whose vertical placement is more
    /// stable than OCR text bboxes.
    #[serde(default)]
    pub score_anchor: Option<NormRect>,
    /// Tight score-badge region projected from `score_anchor`.
    #[serde(default)]
    pub score_region: Option<NormRect>,
    /// The left (ordinary star-map) score shown on every support row.
    #[serde(default)]
    pub star_map_score: Option<u32>,
    /// The right Grand star-map score, present only on Grand support rows.
    #[serde(default)]
    pub grand_star_map_score: Option<u32>,
    #[serde(default)]
    pub score_text: Option<String>,
    #[serde(default)]
    pub score_confidence: Option<f64>,
    /// Which entry of the caller's ``expected_np_names`` list won the fuzzy
    /// match — useful when a servant has multiple candidate NPs.
    pub np_matched_name: String,
    /// Parsed NP level shown at the end of the row. Present only when the
    /// caller enables CN support-detail extraction.
    #[serde(default)]
    pub np_level: Option<u32>,
    /// Current servant level shown above the servant portrait. Present only
    /// when the caller enables support-detail extraction.
    #[serde(default)]
    pub servant_level: Option<u32>,
    /// Current right-side skill panel kind: "owned" or "append".
    #[serde(default)]
    pub skill_panel: Option<String>,
    /// Visible owned skill levels. Missing/unopened levels are `None`.
    #[serde(default)]
    pub skill_levels: Vec<Option<u32>>,
    /// Visible append skill levels. Missing/unopened levels are `None`.
    #[serde(default)]
    pub append_skill_levels: Vec<Option<u32>>,
    /// Per-slot skill recognition diagnostics returned by the sidecar.
    #[serde(default)]
    pub skill_level_diagnostics: Vec<serde_json::Value>,
    /// Debug-only cost of reading this row's details, in milliseconds.
    #[serde(default)]
    pub elapsed_ms: Option<f64>,
}

/// One OCR fragment that fuzzy-matched the expected servant-name or NP-name
/// above its threshold. Surfaced through diagnostics so the debug UI can
/// render misses (a candidate that matched but had no proximity partner).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportCandidate {
    pub text: String,
    pub score: f64,
    pub region: NormRect,
    /// Identifies which expected name / NP candidate won the fuzzy match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_name: Option<String>,
}

/// One raw OCR fragment from the support-list region, regardless of whether
/// it scored above the name / NP fuzzy thresholds. Surfaced so the debug UI
/// can show *why* a match failed — typically the closest NP fragment scored
/// 0.4-0.5 against the expected text, just under the 0.65 threshold,
/// because the mooncell `name_cn` doesn't match the in-game CN string.
/// Without this, the only feedback for a 0-row response was "OCR found N
/// fragments" without any way to see what those fragments said.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportFragment {
    pub text: String,
    pub region: NormRect,
    /// RapidOCR's own per-fragment confidence (independent of our fuzzy
    /// matching). 0.0 when the OCR backend doesn't return a confidence.
    #[serde(default)]
    pub ocr_confidence: f64,
    /// Fuzzy score against the expected servant name (0.0-1.0).
    #[serde(default)]
    pub name_score: f64,
    /// Best fuzzy score across the expected NP list (0.0-1.0); 0.0 when
    /// no NPs were expected.
    #[serde(default)]
    pub best_np_score: f64,
    /// Which expected NP produced ``best_np_score``; empty string when
    /// no NPs were expected.
    #[serde(default)]
    pub best_np_name: String,
}

/// One raw OCR fragment returned by the generic `ocr_region` sidecar
/// command. Used by the enhancement runner for OCR-driven page routing
/// and text/button lookup outside the battle flow.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrFragment {
    pub text: String,
    pub region: NormRect,
    #[serde(default)]
    pub ocr_confidence: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrRegionResult {
    #[serde(default)]
    pub fragments: Vec<OcrFragment>,
    #[serde(default)]
    pub full_text: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancementCurrentLevelResult {
    #[serde(default)]
    pub found: bool,
    #[serde(default)]
    pub current: Option<u32>,
    /// The level cap displayed right of the slash (`118/120`), when the reader
    /// could split and recognize it. `None` leaves the cap unknown.
    #[serde(default)]
    pub max: Option<u32>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub fail_reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelDigitsResult {
    #[serde(default)]
    pub found: bool,
    #[serde(default)]
    pub current: Option<u32>,
    #[serde(default, rename = "max")]
    pub max_level: Option<u32>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub fail_reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BondLevelUpReadResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub bond_level_after: Option<u32>,
    #[serde(default)]
    pub servant_name: Option<String>,
    #[serde(default)]
    pub servant_name_matched: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub servant_match_score: Option<f64>,
    #[serde(default)]
    pub confidence: Option<serde_json::Value>,
    #[serde(default)]
    pub diagnostics: Option<serde_json::Value>,
}

/// Diagnostic payload accompanying every ``find_supports`` response. Always
/// returned (even when ``supports`` is empty) so the debug UI can show
/// "OCR ran but matched nothing" vs. "OCR didn't find any candidates".
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportDiagnostics {
    pub list_region: NormRect,
    pub name_candidates: Vec<SupportCandidate>,
    pub np_candidates: Vec<SupportCandidate>,
    pub fragment_count: u32,
    /// Every OCR fragment (above and below threshold). New in the
    /// fragment-surfacing patch; `#[serde(default)]` keeps the Rust
    /// client compatible with an older sidecar that doesn't emit it.
    #[serde(default)]
    pub fragments: Vec<SupportFragment>,
    /// True when the sidecar synthesized rows from name candidates alone
    /// because the strict pairing path couldn't run (no NPs expected, or
    /// none cleared the NP threshold). Defaults to false for backwards
    /// compatibility with older sidecars.
    #[serde(default)]
    pub name_only_fallback: bool,
    /// Discriminator for `name_only_fallback`: empty string (default)
    /// means strict pairing; "noNpExpected" means CN translation
    /// dropped every NP for this servant; "noNpAboveThreshold" means
    /// at least one NP was expected but none of the OCR fragments
    /// scored high enough — almost always a sign the mooncell CN
    /// translation doesn't match the in-game text.
    #[serde(default)]
    pub name_only_reason: String,
    #[serde(default)]
    pub cv_file: String,
    #[serde(default)]
    pub cv_fingerprint: String,
    #[serde(default)]
    pub support_skill_contour_split: bool,
    #[serde(default)]
    pub support_row_anchor_search_region: Option<NormRect>,
    /// Every "助战编队确认" button bbox currently visible on the support
    /// list, top-to-bottom. Used by the runner to size its scroll swipe
    /// so the lowest visible button lands near the top of the next view
    /// (avoids the legacy fixed-distance swipe overshooting and pushing
    /// the bottom row off-screen).
    #[serde(default)]
    pub confirm_button_anchors: Vec<NormRect>,
    /// Whether at least one Grand servant ("冠位从者") row is currently
    /// visible. The sidecar probes for the red craft-essence icon above
    /// the three CE slots, at a fixed offset from each confirm button.
    /// None means no probe result; callers fall back to the scrollbar.
    #[serde(default)]
    pub is_grand_section_visible: Option<bool>,
    /// Per-row red craft-essence icon scores, aligned with
    /// `confirm_button_anchors`. None means the ROI clipped past the
    /// frame edge. The sidecar classifies scores >= 0.80 as Grand.
    #[serde(default)]
    pub grand_icon_anchor_scores: Vec<Option<f64>>,
    /// Debug-only phase breakdown (`ocrMs`/`detailsMs`/`totalMs`).
    #[serde(default)]
    pub timings: Option<serde_json::Value>,
}

/// Result of a fast region probe (`probe_template`): a single UI template
/// matched inside a normalized region, used to poll for button readiness every
/// 10-30 ms instead of sleeping a fixed second.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeTemplateResult {
    #[serde(default)]
    pub found: bool,
    #[serde(default)]
    pub score: f64,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindSupportsResult {
    pub supports: Vec<SupportRowMatch>,
    pub diagnostics: SupportDiagnostics,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterludeQuestRow {
    pub candidate_id: String,
    pub region: NormRect,
    /// Region containing the row title; used for title fingerprinting.
    pub title_region: NormRect,
    /// Compact visual fingerprint of the title region. The runner compares
    /// these to identify the same quest across list refreshes.
    pub title_signature: String,
    /// ``normal`` | ``quickLink`` | ``freeQuest``.
    pub kind: String,
    pub actionable: bool,
    pub anchor_score: f64,
    pub mean_luma: f64,
    pub mean_saturation: f64,
    pub mean_value: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterludeQuestDiagnostics {
    pub normal_anchor_count: u32,
    pub quick_link_anchor_count: u32,
    pub free_quest_anchor_count: u32,
    pub paired_row_count: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindInterludeQuestRowsResult {
    #[serde(default)]
    pub rows: Vec<InterludeQuestRow>,
    #[serde(default)]
    pub diagnostics: InterludeQuestDiagnostics,
}

// ---------------------------------------------------------------------------
// Screen enum
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Screen {
    Main,
    ChaldeaGate,
    InterludeQuest,
    InterludeStage,
    QuestConfirm,
    TurnLimitQuestConfirm,
    DialogueBattleQuestConfirm,
    NoBattleQuestConfirm,
    FormationLimitDialog,
    FormationConditionDialog,
    FormationSourceDialog,
    FormationUnsatisfiedDialog,
    FrontlineIncompleteDialog,
    AutoFormationDialog,
    EmptySlotAutoFormationDialog,
    FormationEditor,
    TeamConfirmInterlude,
    Dialog,
    DialogSkipConfirm,
    BattleContinue,
    RetreatConfirm,
    RetreatNotice,
    CharmConfirm,
    ServantProfileUpdate,
    MasterMissionUpdate,
    InterludeUnlocked,
    RankUpQuest,
    InterludeList,
    InterludeMap,
    InterludeStory,
    InterludeCompletion,
    TeamConfirm,
    TeamChange,
    OwnedGrandCePopup,
    SupportSelect,
    ServantSelect,
    Battle,
    Attack,
    /// Battle-result drops/loot summary (1st post-battle page).
    BattleResultLoot,
    /// Master/servant EXP gain summary.
    BattleResultExp,
    /// Bond-points summary.
    BattleResultBond,
    /// Final "Continue / Next" page closing out the result sequence.
    BattleResultContinue,
    /// Friend-request prompt that appears after a battle when an
    /// unfriended support was used.
    BattleResultFriendRequest,
    /// AP recovery dialog shown after tapping repeat when AP is insufficient.
    APRecovery,
    Unknown,
}

pub(super) const BATTLE_DETECTION_SCREENS: &[&str] = &[
    "RankUpQuest",
    "TeamConfirm",
    "TeamChange",
    "OwnedGrandCePopup",
    "SupportSelect",
    "ServantSelect",
    "Battle",
    "Attack",
    "BattleResultLoot",
    "BattleResultLootEvent",
    "BattleResultExp",
    "BattleResultExpLevelUp",
    "BattleResultMasterLevelUp",
    "BattleResultBond",
    "BattleResultBondLevelUp",
    "BattleResultContinue",
    "BattleResultFriendRequest",
    "APRecovery",
];

pub(super) const INTERLUDE_DETECTION_SCREENS: &[&str] = &[
    "Main",
    "ChaldeaGate",
    "InterludeQuest",
    "InterludeStage",
    "QuestConfirm",
    "TurnLimitQuestConfirm",
    "DialogueBattleQuestConfirm",
    "NoBattleQuestConfirm",
    "FormationLimitDialog",
    "FormationConditionDialog",
    "FormationSourceDialog",
    "FormationUnsatisfiedDialog",
    "FrontlineIncompleteDialog",
    "AutoFormationDialog",
    "EmptySlotAutoFormationDialog",
    "FormationEditor",
    "TeamConfirmInterlude",
    "Dialog",
    "DialogSkipConfirm",
    "BattleContinue",
    "RetreatConfirm",
    "RetreatNotice",
    "CharmConfirm",
    "ServantProfileUpdate",
    "MasterMissionUpdate",
    "InterludeUnlocked",
    "RankUpQuest",
    "TeamConfirm",
    "TeamChange",
    "SupportSelect",
    "ServantSelect",
    "Battle",
    "Attack",
    "BattleResultLoot",
    "BattleResultLootEvent",
    "BattleResultExp",
    "BattleResultExpLevelUp",
    "BattleResultMasterLevelUp",
    "BattleResultBond",
    "BattleResultBondLevelUp",
    "BattleResultContinue",
    "BattleResultFriendRequest",
    "APRecovery",
];

impl std::fmt::Display for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Main => write!(f, "Main"),
            Self::ChaldeaGate => write!(f, "ChaldeaGate"),
            Self::InterludeQuest => write!(f, "InterludeQuest"),
            Self::InterludeStage => write!(f, "InterludeStage"),
            Self::QuestConfirm => write!(f, "QuestConfirm"),
            Self::TurnLimitQuestConfirm => write!(f, "TurnLimitQuestConfirm"),
            Self::DialogueBattleQuestConfirm => write!(f, "DialogueBattleQuestConfirm"),
            Self::NoBattleQuestConfirm => write!(f, "NoBattleQuestConfirm"),
            Self::FormationLimitDialog => write!(f, "FormationLimitDialog"),
            Self::FormationConditionDialog => write!(f, "FormationConditionDialog"),
            Self::FormationSourceDialog => write!(f, "FormationSourceDialog"),
            Self::FormationUnsatisfiedDialog => write!(f, "FormationUnsatisfiedDialog"),
            Self::FrontlineIncompleteDialog => write!(f, "FrontlineIncompleteDialog"),
            Self::AutoFormationDialog => write!(f, "AutoFormationDialog"),
            Self::EmptySlotAutoFormationDialog => write!(f, "EmptySlotAutoFormationDialog"),
            Self::FormationEditor => write!(f, "FormationEditor"),
            Self::TeamConfirmInterlude => write!(f, "TeamConfirmInterlude"),
            Self::Dialog => write!(f, "Dialog"),
            Self::DialogSkipConfirm => write!(f, "DialogSkipConfirm"),
            Self::BattleContinue => write!(f, "BattleContinue"),
            Self::RetreatConfirm => write!(f, "RetreatConfirm"),
            Self::RetreatNotice => write!(f, "RetreatNotice"),
            Self::CharmConfirm => write!(f, "CharmConfirm"),
            Self::ServantProfileUpdate => write!(f, "ServantProfileUpdate"),
            Self::MasterMissionUpdate => write!(f, "MasterMissionUpdate"),
            Self::InterludeUnlocked => write!(f, "InterludeUnlocked"),
            Self::RankUpQuest => write!(f, "RankUpQuest"),
            Self::InterludeList => write!(f, "InterludeList"),
            Self::InterludeMap => write!(f, "InterludeMap"),
            Self::InterludeStory => write!(f, "InterludeStory"),
            Self::InterludeCompletion => write!(f, "InterludeCompletion"),
            Self::TeamConfirm => write!(f, "TeamConfirm"),
            Self::TeamChange => write!(f, "TeamChange"),
            Self::OwnedGrandCePopup => write!(f, "OwnedGrandCePopup"),
            Self::SupportSelect => write!(f, "SupportSelect"),
            Self::ServantSelect => write!(f, "ServantSelect"),
            Self::Battle => write!(f, "Battle"),
            Self::Attack => write!(f, "Attack"),
            Self::BattleResultLoot => write!(f, "BattleResultLoot"),
            Self::BattleResultExp => write!(f, "BattleResultExp"),
            Self::BattleResultBond => write!(f, "BattleResultBond"),
            Self::BattleResultContinue => write!(f, "BattleResultContinue"),
            Self::BattleResultFriendRequest => write!(f, "BattleResultFriendRequest"),
            Self::APRecovery => write!(f, "APRecovery"),
            Self::Unknown => write!(f, "Unknown"),
        }
    }
}

impl FromStr for Screen {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let screen = match s {
            "Main" => Self::Main,
            "ChaldeaGate" => Self::ChaldeaGate,
            "InterludeQuest" => Self::InterludeQuest,
            "InterludeStage" => Self::InterludeStage,
            "QuestConfirm" => Self::QuestConfirm,
            "TurnLimitQuestConfirm" => Self::TurnLimitQuestConfirm,
            "DialogueBattleQuestConfirm" => Self::DialogueBattleQuestConfirm,
            "NoBattleQuestConfirm" => Self::NoBattleQuestConfirm,
            "FormationLimitDialog" => Self::FormationLimitDialog,
            "FormationConditionDialog" => Self::FormationConditionDialog,
            "FormationSourceDialog" => Self::FormationSourceDialog,
            "FormationUnsatisfiedDialog" => Self::FormationUnsatisfiedDialog,
            "FrontlineIncompleteDialog" => Self::FrontlineIncompleteDialog,
            "AutoFormationDialog" => Self::AutoFormationDialog,
            "EmptySlotAutoFormationDialog" => Self::EmptySlotAutoFormationDialog,
            "FormationEditor" => Self::FormationEditor,
            "TeamConfirmInterlude" => Self::TeamConfirmInterlude,
            "Dialog" => Self::Dialog,
            "DialogSkipConfirm" => Self::DialogSkipConfirm,
            "BattleContinue" => Self::BattleContinue,
            "RetreatConfirm" => Self::RetreatConfirm,
            "RetreatNotice" => Self::RetreatNotice,
            "CharmConfirm" => Self::CharmConfirm,
            "ServantProfileUpdate" => Self::ServantProfileUpdate,
            "MasterMissionUpdate" => Self::MasterMissionUpdate,
            "InterludeUnlocked" => Self::InterludeUnlocked,
            "RankUpQuest" => Self::RankUpQuest,
            "InterludeList" => Self::InterludeList,
            "InterludeMap" => Self::InterludeMap,
            "InterludeStory" => Self::InterludeStory,
            "InterludeCompletion" => Self::InterludeCompletion,
            "TeamConfirm" => Self::TeamConfirm,
            "TeamChange" => Self::TeamChange,
            "OwnedGrandCePopup" => Self::OwnedGrandCePopup,
            "SupportSelect" => Self::SupportSelect,
            "ServantSelect" => Self::ServantSelect,
            "Battle" => Self::Battle,
            "Attack" => Self::Attack,
            "BattleResultLoot" | "BattleResultLootEvent" => Self::BattleResultLoot,
            "BattleResultExp" | "BattleResultExpLevelUp" | "BattleResultMasterLevelUp" => {
                Self::BattleResultExp
            }
            "BattleResultBond" | "BattleResultBondLevelUp" => Self::BattleResultBond,
            "BattleResultContinue" => Self::BattleResultContinue,
            "BattleResultFriendRequest" => Self::BattleResultFriendRequest,
            "APRecovery" => Self::APRecovery,
            _ => Self::Unknown,
        };
        Ok(screen)
    }
}
