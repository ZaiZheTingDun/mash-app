//! Rebind legacy positions against the *old* lineup before rendering each
//! position in the new one. The existing member metadata pass then resolves
//! the owning servant and support flag for every normal and Grand action.
use super::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Map, Value};

pub(super) fn scenes<T: Serialize + DeserializeOwned>(
    scenes: &[T],
    previous: &Project,
    next: &Project,
) -> Result<Vec<T>, String> {
    let mut document = serde_json::to_value(scenes).map_err(|error| error.to_string())?;
    relocate(&mut document, previous, next);
    member_references::canonicalize_member_metadata(&mut document, &json!(next), true)?;
    serde_json::from_value(document).map_err(|error| error.to_string())
}

fn relocate(value: &mut Value, previous: &Project, next: &Project) {
    match value {
        Value::Array(values) => {
            for item in values {
                relocate(item, previous, next);
            }
        }
        Value::Object(object) => {
            if object.contains_key("slotIndex") {
                relocate_index(object, previous, next);
            }
            // Source actions use servantMemberId. Conditions and main output
            // use memberId with a front-line-only position.
            for (field, member_key) in [
                ("servant", "servantMemberId"),
                ("servant", "memberId"),
                ("card", "memberId"),
                ("target", "targetMemberId"),
                ("front", "frontMemberId"),
                ("back", "backMemberId"),
            ] {
                if object.contains_key(member_key) {
                    relocate_position(object, field, member_key, previous, next);
                }
            }
            for child in object.values_mut() {
                relocate(child, previous, next);
            }
        }
        _ => {}
    }
}

fn relocate_position(
    object: &mut Map<String, Value>,
    field: &str,
    member_key: &str,
    previous: &Project,
    next: &Project,
) {
    let Some(position) = object
        .get(field)
        .and_then(Value::as_str)
        .and_then(|value| value.strip_prefix("servant_"))
    else {
        return;
    };
    let (number, suffix) = position.split_at(position.find('_').unwrap_or(position.len()));
    let Some(old_index) = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) else {
        return;
    };
    let member = object[member_key]
        .as_str()
        .or_else(|| previous.slots.get(old_index).map(|slot| slot.id.as_str()));
    let Some((index, slot)) = next
        .slots
        .iter()
        .enumerate()
        .find(|(_, slot)| Some(slot.id.as_str()) == member)
    else {
        return;
    };
    // Attacks and conditions keep the original front-line fallback when a
    // selected member moves to the reserve. Its stable ID remains authoritative.
    if member_key != "memberId" || index < 3 {
        object.insert(
            field.into(),
            json!(format!("servant_{}{suffix}", index + 1)),
        );
    }
    object.insert(member_key.into(), json!(slot.id));
}

fn relocate_index(object: &mut Map<String, Value>, previous: &Project, next: &Project) {
    if object.get("grandServant") == Some(&Value::Bool(true)) {
        return;
    }
    let member = object["memberId"].as_str().or_else(|| {
        let slot = object["slotIndex"]
            .as_u64()
            .and_then(|index| previous.slots.get(index as usize));
        slot.or_else(|| {
            // Older rules may have no slot index, only the servant + support pair.
            let servant = object["servantId"].as_u64()?;
            previous.slots.iter().find(|slot| {
                let support = slot.kind == "support";
                let id = if support {
                    previous.support_servant_id
                } else {
                    slot.servant_id
                };
                object["isSupport"] == support && id.map(u64::from) == Some(servant)
            })
        })
        .map(|slot| slot.id.as_str())
    });
    if let Some((index, slot)) = next
        .slots
        .iter()
        .enumerate()
        .find(|(_, slot)| Some(slot.id.as_str()) == member)
    {
        object.insert("memberId".into(), json!(slot.id));
        object.insert("slotIndex".into(), json!(index));
    }
}

pub(super) fn refresh_priorities(scenes: &mut [BattleScene], next: &Project) {
    for turn in scenes.iter_mut().flat_map(|scene| &mut scene.turns) {
        let priority = &mut turn.critical_strategy.member_priority;
        priority.retain(|entry| entry.servant_id.is_some() && entry.member_id.is_some());
        for (index, slot) in next.slots.iter().enumerate() {
            let is_support = slot.kind == "support";
            let servant_id = if is_support {
                next.support_servant_id
            } else {
                slot.servant_id
            };
            if servant_id.is_some()
                && !priority
                    .iter()
                    .any(|entry| entry.member_id.as_ref() == Some(&slot.id))
            {
                priority.push(AttackMemberPriorityItem {
                    member_id: Some(slot.id.clone()),
                    slot_index: index as u32,
                    servant_id,
                    is_support,
                });
            }
        }
    }
}
