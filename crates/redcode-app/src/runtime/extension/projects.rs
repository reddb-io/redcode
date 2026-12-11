//! 1:1 port of `packages/app/src/runtime/extension/projects.ts`.

use crate::gui_extensions::sdk::registries::{MenuItem, ProjectMenuItem};

/// Minimal host surface needed by [`use_project_menu_items`].
pub trait ProjectMenuHost {
    /// Lists every contributed [`MenuItem`] in contribution order.
    fn list_menu_items(&self) -> Vec<MenuItem>;
}

impl ProjectMenuHost for [MenuItem] {
    fn list_menu_items(&self) -> Vec<MenuItem> {
        self.to_vec()
    }
}

impl ProjectMenuHost for Vec<MenuItem> {
    fn list_menu_items(&self) -> Vec<MenuItem> {
        self.clone()
    }
}

/// Filters `items` to `MenuItem::Project` contributions and sorts them in ascending `order`
/// (defaulting to `0`, preserving contribution order on ties).
pub fn project_menu_items(items: &[MenuItem]) -> Vec<ProjectMenuItem> {
    let mut projects: Vec<ProjectMenuItem> = items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Project(project) => Some(project.clone()),
            _ => None,
        })
        .collect();
    projects.sort_by_key(|item| item.order.unwrap_or(0));
    projects
}

/// `MenuItem` `"project"` contributions, in order (`useProjectMenuItems`).
pub fn use_project_menu_items<H: ProjectMenuHost + ?Sized>(host: &H) -> Vec<ProjectMenuItem> {
    project_menu_items(&host.list_menu_items())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::registries::{
        ServerAddMenuItem, ServerRowMenuItem, SessionPanelMenuItem,
    };
    use std::sync::{Arc, Mutex};

    struct FakeHost {
        items: Vec<MenuItem>,
    }

    impl ProjectMenuHost for FakeHost {
        fn list_menu_items(&self) -> Vec<MenuItem> {
            self.items.clone()
        }
    }

    fn project_item(id: &str, order: Option<i32>, log: &Arc<Mutex<Vec<String>>>) -> MenuItem {
        let log = Arc::clone(log);
        let id_owned = id.to_owned();
        MenuItem::Project(ProjectMenuItem {
            id: id.to_owned(),
            title: format!("Title {id}"),
            order,
            run: Arc::new(move |server, dir| {
                log.lock()
                    .unwrap()
                    .push(format!("{id_owned}:{server}:{dir}"));
            }),
        })
    }

    #[test]
    fn filters_project_menu_items_and_stably_sorts_by_order_defaulting_to_zero() {
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let host = FakeHost {
            items: vec![
                MenuItem::SessionPanel(SessionPanelMenuItem {
                    id: "panel-1".to_owned(),
                    title: "Panel".to_owned(),
                    order: Some(-10),
                    icon: None,
                    keybind: None,
                    run: Arc::new(|| {}),
                }),
                project_item("default-first", None, &log),
                project_item("later", Some(20), &log),
                MenuItem::ServerAdd(ServerAddMenuItem {
                    id: "add-ssh".to_owned(),
                    title: "SSH".to_owned(),
                    order: Some(1),
                    run: Arc::new(|_| {}),
                }),
                project_item("explicit-zero", Some(0), &log),
                project_item("negative", Some(-5), &log),
                MenuItem::ServerRow(ServerRowMenuItem {
                    id: "row-1".to_owned(),
                    title: "Row".to_owned(),
                    order: None,
                    when: None,
                    enabled: None,
                    run: Arc::new(|_| {}),
                }),
                project_item("early", Some(5), &log),
                project_item("default-second", None, &log),
            ],
        };

        let ordered = use_project_menu_items(&host);
        let ids: Vec<&str> = ordered.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "negative",
                "default-first",
                "explicit-zero",
                "default-second",
                "early",
                "later",
            ]
        );

        (ordered[0].run)("local", "/repo");
        assert_eq!(
            *log.lock().unwrap(),
            vec!["negative:local:/repo".to_owned()]
        );
    }

    #[test]
    fn returns_empty_when_no_project_items_are_contributed() {
        let items: Vec<MenuItem> = vec![MenuItem::ServerAdd(ServerAddMenuItem {
            id: "only-add".to_owned(),
            title: "Add".to_owned(),
            order: None,
            run: Arc::new(|_| {}),
        })];
        assert!(use_project_menu_items(&items).is_empty());
    }
}
