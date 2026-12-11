//! 1:1 port of `packages/app/src/home/projects/reveal.ts`.

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::shell::layout::helpers::error_message;
use crate::shell::state::layout::LocalProject;
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::ui::data_display::project_avatar::data::display_name;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealToastVariant {
    Default,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevealToast {
    pub variant: RevealToastVariant,
    pub title: String,
    pub description: String,
}

pub type RevealPathFuture = Pin<Box<dyn Future<Output = Result<bool, Value>> + Send>>;
pub type RevealPathFn = Arc<dyn Fn(&str) -> RevealPathFuture + Send + Sync>;
pub type ShowRevealToastFn = Arc<dyn Fn(RevealToast) + Send + Sync>;

#[derive(Clone)]
pub struct RevealProjectController {
    language: LanguageContext,
    platform_kind: PlatformKind,
    reveal_path: Option<RevealPathFn>,
    show_toast: ShowRevealToastFn,
}

impl RevealProjectController {
    pub fn available(&self, conn: &ServerConnectionAny) -> bool {
        self.platform_kind == PlatformKind::Desktop
            && self.reveal_path.is_some()
            && ServerConnection::local(Some(conn))
    }

    pub async fn reveal(&self, conn: &ServerConnectionAny, project: &LocalProject) {
        let Some(ref reveal_path) = self.reveal_path else {
            return;
        };
        if !self.available(conn) {
            return;
        }

        match reveal_path(&project.worktree).await {
            Ok(true) => {}
            Ok(false) => {
                let name = display_name(
                    project.project.as_ref().and_then(|p| p.name.as_deref()),
                    &project.worktree,
                );
                let mut params = UiI18nParams::new();
                params.insert("name".to_owned(), UiI18nParamValue::String(name));
                (self.show_toast)(RevealToast {
                    variant: RevealToastVariant::Error,
                    title: self.language.t("home.project.missing.title", None),
                    description: self
                        .language
                        .t("home.project.missing.description", Some(&params)),
                });
            }
            Err(cause) => {
                let fallback = self.language.t("common.requestFailed", None);
                (self.show_toast)(RevealToast {
                    variant: RevealToastVariant::Default,
                    title: fallback.clone(),
                    description: error_message(&cause, &fallback),
                });
            }
        }
    }
}

pub fn use_reveal_project(
    language: LanguageContext,
    platform_kind: PlatformKind,
    reveal_path: Option<RevealPathFn>,
    show_toast: ShowRevealToastFn,
) -> RevealProjectController {
    RevealProjectController {
        language,
        platform_kind,
        reveal_path,
        show_toast,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::ServerSidecar;
    use crate::runtime::server::types::Project;
    use serde_json::json;
    use std::sync::Mutex;

    fn local_sidecar() -> ServerConnectionAny {
        ServerConnectionAny::Sidecar(ServerSidecar {
            variant: "base".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn remote_http() -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "https://remote.example".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("home.project.missing.title", "Project folder not found"),
            (
                "home.project.missing.description",
                "Could not find {{name}} on disk.",
            ),
        ]);
        lang
    }

    #[test]
    fn available_requires_desktop_reveal_path_and_local_server() {
        let lang = test_language();
        let noop_toast: ShowRevealToastFn = Arc::new(|_| {});
        let reveal_ok: RevealPathFn = Arc::new(|_| Box::pin(async { Ok(true) }));

        let desktop = use_reveal_project(
            lang.clone(),
            PlatformKind::Desktop,
            Some(Arc::clone(&reveal_ok)),
            Arc::clone(&noop_toast),
        );
        assert!(desktop.available(&local_sidecar()));
        assert!(!desktop.available(&remote_http()));

        let web = use_reveal_project(
            lang.clone(),
            PlatformKind::Web,
            Some(Arc::clone(&reveal_ok)),
            Arc::clone(&noop_toast),
        );
        assert!(!web.available(&local_sidecar()));

        let without_fn = use_reveal_project(lang, PlatformKind::Desktop, None, noop_toast);
        assert!(!without_fn.available(&local_sidecar()));
    }

    #[tokio::test]
    async fn reveals_silently_on_success_and_toasts_on_missing_or_error() {
        let toasts: Arc<Mutex<Vec<RevealToast>>> = Arc::new(Mutex::new(Vec::new()));
        let revealed_paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        let paths_ok = Arc::clone(&revealed_paths);
        let toasts_ok = Arc::clone(&toasts);
        let controller_ok = use_reveal_project(
            test_language(),
            PlatformKind::Desktop,
            Some(Arc::new(move |path: &str| {
                paths_ok.lock().unwrap().push(path.to_owned());
                Box::pin(async { Ok(true) })
            })),
            Arc::new(move |t| toasts_ok.lock().unwrap().push(t)),
        );

        let project = LocalProject {
            project: Some(Project {
                id: "prj_1".to_owned(),
                worktree: "/repo/redcode".to_owned(),
                name: Some("RedCode".to_owned()),
                ..Project::default()
            }),
            worktree: "/repo/redcode".to_owned(),
            expanded: true,
        };

        // Remote server is skipped without calling reveal_path.
        controller_ok.reveal(&remote_http(), &project).await;
        assert!(revealed_paths.lock().unwrap().is_empty());

        // Local server succeeds with no toast.
        controller_ok.reveal(&local_sidecar(), &project).await;
        assert_eq!(*revealed_paths.lock().unwrap(), vec!["/repo/redcode"]);
        assert!(toasts.lock().unwrap().is_empty());

        // Returning false emits an error toast with interpolated project display name.
        let toasts_missing = Arc::clone(&toasts);
        let controller_missing = use_reveal_project(
            test_language(),
            PlatformKind::Desktop,
            Some(Arc::new(|_| Box::pin(async { Ok(false) }))),
            Arc::new(move |t| toasts_missing.lock().unwrap().push(t)),
        );
        controller_missing.reveal(&local_sidecar(), &project).await;
        assert_eq!(
            *toasts.lock().unwrap(),
            vec![RevealToast {
                variant: RevealToastVariant::Error,
                title: "Project folder not found".to_owned(),
                description: "Could not find RedCode on disk.".to_owned(),
            }]
        );

        // Rejecting emits a default toast using errorMessage fallback.
        toasts.lock().unwrap().clear();
        let toasts_err = Arc::clone(&toasts);
        let controller_err = use_reveal_project(
            test_language(),
            PlatformKind::Desktop,
            Some(Arc::new(|_| {
                Box::pin(async { Err(json!({ "data": { "message": "permission denied" } })) })
            })),
            Arc::new(move |t| toasts_err.lock().unwrap().push(t)),
        );
        controller_err.reveal(&local_sidecar(), &project).await;
        assert_eq!(
            *toasts.lock().unwrap(),
            vec![RevealToast {
                variant: RevealToastVariant::Default,
                title: "Request failed".to_owned(),
                description: "permission denied".to_owned(),
            }]
        );
    }
}
