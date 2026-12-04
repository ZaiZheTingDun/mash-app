use semver::Version;
use serde_json::Value;

pub(super) fn format_update_notes(
    current_version: &str,
    target_version: &str,
    target_notes: Option<&str>,
    history: &Value,
) -> Option<String> {
    let target_notes = target_notes.map(str::trim).filter(|notes| {
        !notes.is_empty() && !notes.eq_ignore_ascii_case(&format!("Mash {target_version}"))
    });
    let (Ok(current), Ok(target), Some(history)) = (
        Version::parse(current_version),
        Version::parse(target_version),
        history.as_object(),
    ) else {
        return target_notes.map(str::to_owned);
    };

    let mut intermediate: Vec<_> = history
        .iter()
        .filter_map(|(version, notes)| {
            let version = Version::parse(version).ok()?;
            let notes = notes.as_str()?.trim();
            (version.cmp_precedence(&current).is_gt()
                && version.cmp_precedence(&target).is_lt()
                && !notes.is_empty())
            .then_some((version, notes))
        })
        .collect();
    if intermediate.is_empty() {
        return target_notes.map(str::to_owned);
    }

    intermediate.sort_by(|(left, _), (right, _)| right.cmp_precedence(left));
    let sections = target_notes
        .map(|notes| format!("v{target}\n\n{notes}"))
        .into_iter()
        .chain(
            intermediate
                .into_iter()
                .map(|(version, notes)| format!("v{version}\n\n{notes}")),
        );
    Some(sections.collect::<Vec<_>>().join("\n\n"))
}
