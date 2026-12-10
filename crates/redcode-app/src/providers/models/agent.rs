//! 1:1 port of `packages/app/src/providers/models/agent.ts`.

pub trait NamedAgent {
    fn name(&self) -> &str;
    fn color(&self) -> Option<&str> {
        None
    }
}

pub fn resolve_agent<'a, T: NamedAgent>(items: &'a [T], name: Option<&str>) -> Option<&'a T> {
    if let Some(requested) = name
        && let Some(found) = items.iter().find(|item| item.name() == requested)
    {
        return Some(found);
    }
    items
        .iter()
        .find(|item| item.name() == "build")
        .or_else(|| items.first())
}

// The TUI's built-in order, so a built-in agent keeps its colour whatever order the server lists agents in.
const BUILTINS: [&str; 5] = ["build", "plan", "design", "question", "creator"];

fn is_hex_color(value: &str) -> bool {
    let Some(rest) = value.strip_prefix('#') else {
        return false;
    };
    (rest.len() == 3 || rest.len() == 6) && rest.bytes().all(|b| b.is_ascii_hexdigit())
}

/// An agent's identity colour, as a CSS colour for marks such as a dot or a border tint, never for text:
/// the agent's own `color` when it is a hex colour, otherwise one of the design system's six categorical
/// series, chosen like the TUI by built-in order and then by the agent's position among the visible agents.
pub fn agent_color<T: NamedAgent>(items: &[T], name: &str) -> String {
    let index = items.iter().position(|item| item.name() == name);
    if let Some(color) = index.and_then(|i| items[i].color())
        && is_hex_color(color)
    {
        return color.to_owned();
    }
    let builtin = BUILTINS.iter().position(|&b| b == name);
    let position = match (index, builtin) {
        (None, _) => 0,
        (Some(idx), None) => idx,
        (Some(_), Some(b)) => b,
    };
    format!("var(--reddb-color-series-{})", (position % 6) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestAgent {
        name: &'static str,
        color: Option<&'static str>,
    }

    impl NamedAgent for TestAgent {
        fn name(&self) -> &str {
            self.name
        }
        fn color(&self) -> Option<&str> {
            self.color
        }
    }

    fn agent(name: &'static str) -> TestAgent {
        TestAgent { name, color: None }
    }

    #[test]
    fn resolve_agent_selects_requested_build_or_first() {
        let agents = [agent("plan"), agent("build"), agent("custom")];
        assert_eq!(
            resolve_agent(&agents, Some("custom")).map(NamedAgent::name),
            Some("custom")
        );
        assert_eq!(
            resolve_agent(&agents, None).map(NamedAgent::name),
            Some("build")
        );
        assert_eq!(
            resolve_agent(&agents, Some("missing")).map(NamedAgent::name),
            Some("build")
        );
        let custom_only = [agent("custom")];
        assert_eq!(
            resolve_agent(&custom_only, Some("missing")).map(NamedAgent::name),
            Some("custom")
        );
    }

    #[test]
    fn agent_color_keeps_builtins_honours_hex_and_cycles_series() {
        let visible = [
            agent("custom"),
            agent("plan"),
            agent("build"),
            TestAgent {
                name: "tinted",
                color: Some("#3366FF"),
            },
            TestAgent {
                name: "named",
                color: Some("primary"),
            },
            agent("a"),
            agent("b"),
            agent("c"),
            agent("creator"),
        ];

        assert_eq!(agent_color(&visible, "build"), "var(--reddb-color-series-1)");
        assert_eq!(agent_color(&visible, "plan"), "var(--reddb-color-series-2)");
        assert_eq!(
            agent_color(&visible, "creator"),
            "var(--reddb-color-series-5)"
        );
        assert_eq!(
            agent_color(&visible, "custom"),
            "var(--reddb-color-series-1)"
        );
        assert_eq!(agent_color(&visible, "tinted"), "#3366FF");
        assert_eq!(
            agent_color(&visible, "named"),
            "var(--reddb-color-series-5)"
        );
        assert_eq!(agent_color(&visible, "c"), "var(--reddb-color-series-2)");
        assert_eq!(
            agent_color(&visible, "missing"),
            "var(--reddb-color-series-1)"
        );
    }
}
