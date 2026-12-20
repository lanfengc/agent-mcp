use super::catalog::{self, Tool};

const CORE: &[&str] = &[
    "desktop_list_windows",
    "desktop_observe",
    "desktop_act",
    "desktop_wait",
    "desktop_restore",
    "desktop_skills_get",
];

pub(super) const GUIDE: &str = "Start with desktop_list_windows. Use desktop_observe for that window_id. Auto tries controls, local OCR and then an image. Use mode tree for controls only. Never click a suspect blank capture. Use desktop_act with qualified refs or capture_id and verify with a wait step. Observe again after a change or failure. Do not repeat delivered steps. Read desktop_skills_get with name desktop or platform for details.";

pub(super) fn tools(core: bool) -> Vec<Tool> {
    let mut tools = catalog::tools();
    for (source, alias) in [
        ("desktop_snapshot", "desktop_observe"),
        ("desktop_batch", "desktop_act"),
    ] {
        if let Some(mut tool) = tools.iter().find(|tool| tool.name == source).cloned() {
            tool.name = alias.to_string();
            tools.push(tool);
        }
    }
    if core {
        tools.retain(|tool| CORE.contains(&tool.name.as_str()));
    }
    tools
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_keeps_the_cli_and_core_advertises_only_supported_calls() {
        let all = tools(false);
        let core = tools(true);
        assert_eq!(all.len(), catalog::tools().len() + 2);
        assert_eq!(core.len(), CORE.len());
        for name in CORE {
            for set in [&all, &core] {
                let count = set
                    .iter()
                    .filter(|tool| tool.definition()["name"] == *name)
                    .count();
                assert_eq!(count, 1, "{name}");
            }
        }
        for word in GUIDE.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.starts_with("desktop_") {
                assert!(CORE.contains(&word));
            }
        }
    }
}
