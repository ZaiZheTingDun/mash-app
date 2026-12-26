use super::*;

/// Discard incomplete card reads even when the sidecar supplied a glow result.
pub(crate) fn resolve_np_cards(
    mut nps: Vec<NoblePhantasmMatch>,
) -> Option<Vec<NoblePhantasmMatch>> {
    if nps.len() != 3 {
        return None;
    }
    for np in &mut nps {
        np.ready = np.card_ready?;
        np.ready_source = Some("card".into());
    }
    Some(nps)
}

pub(crate) fn np_gauge_digit_read_complete(nps: &[NoblePhantasmMatch]) -> bool {
    nps.len() == 3 && nps.iter().all(|np| np.gauge_hundreds_visible.is_some())
}

/// Median brightness per slot for the live debug overlay only.
pub(crate) fn aggregate_np_gauge_samples(
    samples: &[Vec<NoblePhantasmMatch>],
) -> Vec<NoblePhantasmMatch> {
    let mut slot_ids = Vec::new();
    for sample in samples {
        for slot in sample {
            if !slot_ids.contains(&slot.slot) {
                slot_ids.push(slot.slot);
            }
        }
    }
    slot_ids.sort_unstable();

    slot_ids
        .into_iter()
        .filter_map(|slot_id| {
            let mut readings: Vec<(f64, NoblePhantasmMatch)> = samples
                .iter()
                .filter_map(|sample| {
                    sample
                        .iter()
                        .find(|slot| slot.slot == slot_id)
                        .and_then(|slot| slot.np_glow_score.map(|score| (score, slot.clone())))
                })
                .collect();
            if readings.len() < NP_GAUGE_MIN_VALID_SAMPLES {
                return None;
            }

            readings.sort_by(|left, right| left.0.total_cmp(&right.0));
            let median = if readings.len() % 2 == 1 {
                readings[readings.len() / 2].0
            } else {
                let upper = readings.len() / 2;
                (readings[upper - 1].0 + readings[upper].0) / 2.0
            };
            let mut representative = readings[readings.len() / 2].1.clone();
            let ready = median >= NP_GAUGE_GLOW_READY_THRESHOLD;
            representative.ready = ready;
            representative.ready_source = Some("glow".into());
            representative.np_glow_score = Some(median);
            representative.np_glow_ready = Some(ready);
            Some(representative)
        })
        .collect()
}

/// Aggregate one-second NP-gauge digit samples by majority vote. The sidecar
/// reports whether the gauge is at least 100% using the recognized percentage
/// or the fixed hundreds slot.
pub(crate) fn aggregate_np_gauge_digit_samples(
    samples: &[Vec<NoblePhantasmMatch>],
) -> Vec<NoblePhantasmMatch> {
    let mut slot_ids = Vec::new();
    for sample in samples {
        for slot in sample {
            if !slot_ids.contains(&slot.slot) {
                slot_ids.push(slot.slot);
            }
        }
    }
    slot_ids.sort_unstable();

    slot_ids
        .into_iter()
        .filter_map(|slot_id| {
            let readings: Vec<(bool, NoblePhantasmMatch)> = samples
                .iter()
                .filter_map(|sample| {
                    sample
                        .iter()
                        .find(|slot| slot.slot == slot_id)
                        .and_then(|slot| {
                            slot.gauge_hundreds_visible
                                .map(|visible| (visible, slot.clone()))
                        })
                })
                .collect();
            if readings.len() < NP_GAUGE_MIN_VALID_SAMPLES {
                return None;
            }

            let visible_count = readings.iter().filter(|(visible, _)| *visible).count();
            let ready = visible_count * 2 > readings.len();
            let mut representative = readings[readings.len() / 2].1.clone();
            representative.ready = ready;
            representative.ready_source = Some("gaugeDigits".into());
            representative.gauge_hundreds_visible = Some(ready);
            representative.gauge_digit_count = Some(if ready { 3 } else { 2 });
            Some(representative)
        })
        .collect()
}

pub(crate) fn np_gauge_sample_window_complete(elapsed: Duration, sample_count: usize) -> bool {
    elapsed >= NP_GAUGE_SAMPLE_WINDOW && sample_count >= NP_GAUGE_MIN_VALID_SAMPLES
}

pub(crate) fn np_condition_matches(
    condition: &crate::AdvancedNpSlotCondition,
    nps: &[NoblePhantasmMatch],
) -> bool {
    let Some(index) = parse_index(&condition.servant, "servant_") else {
        return false;
    };
    nps.iter()
        .find(|np| np.slot as usize == index)
        .map(|np| np.ready == condition.ready)
        .unwrap_or(false)
}
