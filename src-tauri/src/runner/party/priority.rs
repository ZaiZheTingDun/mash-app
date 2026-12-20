use super::*;

/// Bind every entry to the same pre-attack lineup. Keep unresolved rows in
/// place: they can be filled by a fallback, but are not explicit empty rows.
pub(crate) fn grand_attack_priority(
    members: &[Option<PartyMemberRuntime>; 6],
    priority: &[AttackCard],
) -> Vec<AttackCard> {
    let mut resolved = priority.to_vec();
    for entry in &mut resolved {
        let Some(kind) = grand_priority_card_kind(entry) else {
            continue;
        };
        let position = if let Some(id) = &entry.member_id {
            members[..3]
                .iter()
                .position(|slot| slot.as_ref().and_then(|m| m.member_id.as_ref()) == Some(id))
        } else if let Some(servant_id) = entry.servant_id {
            members[..3].iter().position(|slot| {
                slot.as_ref().is_some_and(|m| {
                    m.servant_id == Some(servant_id) && m.is_support == entry.is_support
                })
            })
        } else {
            // Legacy position-only entries already refer to the current hand.
            continue;
        };
        entry.card = position.map(|index| format!("servant_{}_{kind}", index + 1));
    }
    resolved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::tests::frontline_member;
    use serde_json::json;

    #[test]
    fn grand_priority_relocates_by_member_and_preserves_positions_and_fallbacks() {
        let mut members = [
            frontline_member("support", 1, 10, true),
            frontline_member("ally", 2, 20, false),
            frontline_member("owned", 3, 10, false),
            None,
            None,
            None,
        ];
        let priorities: Vec<AttackCard> = serde_json::from_value(json!([
            {"id":"a","card":"servant_1_np","memberId":"owned","servantId":10},
            {"id":"b","card":"servant_2_arts","servantId":10,"isSupport":true,"commandCodeId":5},
            {"id":"c","card":"servant_2_quick"},
            {"id":"d","card":"servant_3_buster","memberId":"ally","commandCodeId":7},
            {"id":"e","card":"servant_1_np","memberId":"gone","servantId":10},
            {"id":"f","card":"servant_4_quick","memberId":"owned","commandCodeId":8}
        ]))
        .unwrap();
        let resolved = grand_attack_priority(&members, &priorities);
        assert_eq!(resolved[0].card.as_deref(), Some("servant_3_np"));
        assert_eq!(resolved[1].card.as_deref(), Some("servant_1_arts"));
        assert_eq!(resolved[1].command_code_id, Some(5));
        assert_eq!(resolved[2].card.as_deref(), Some("servant_2_quick"));
        assert_eq!(resolved[3].card.as_deref(), Some("servant_2_buster"));
        assert_eq!(resolved[3].command_code_id, Some(7));
        assert_eq!(resolved[4].card, None);
        assert_eq!(resolved[5].card.as_deref(), Some("servant_3_quick"));
        assert_eq!(resolved[5].command_code_id, Some(8));
        members.swap(2, 3);
        let resolved = grand_attack_priority(&members, &priorities);
        assert_eq!(resolved[0].card, None);
        assert_eq!(resolved[0].member_id.as_deref(), Some("owned"));
        assert_eq!(resolved[5].card, None);
        assert_eq!(priorities[0].card.as_deref(), Some("servant_1_np"));
    }
}
