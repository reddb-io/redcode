//! Explicit account-bound discovery. Keep the open picker and its search field alive.
use crate::{ConnectHost, ConnectJob, ConnectRequest, catalog};
use opencode_kit::{client::Server, integration::location_query, servers::ServerKey};
use opencode_ui::{
    palette::{Pal, kit},
    style::UI,
    widgets::button,
};
use rune::{El, Tx, row, text};
use rune_kit::ButtonVariant;

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    server: ServerKey,
    dir: Option<String>,
    pid: String,
    integration: String,
    credential: String,
}

pub type Discovery = Result<(bool, catalog::ProviderModelsRead), &'static str>;

fn current(host: &dyn ConnectHost, target: &Target) -> bool {
    if host.server_key() != target.server {
        return false;
    }
    let active = host.active_directory();
    let scope = crate::connect_target_dir(host)
        .unwrap_or_else(|| (!active.is_empty()).then_some(active.as_str()));
    scope == target.dir.as_deref()
        && catalog::integration_of(host, scope, &target.integration)
            .and_then(|i| i.accounts().first().copied())
            .is_some_and(|a| a.id == target.credential)
}

pub fn bar<H: ConnectHost + 'static>(
    host: &H,
    p: &Pal,
    dir: Option<&str>,
    pid: &str,
) -> Option<El> {
    let provider = catalog::provider_infos(host, dir)?
        .iter()
        .find(|x| x.id == pid)?;
    let status = provider.catalog.as_ref()?;
    let iid = provider.integration.as_deref().unwrap_or(pid);
    let integration = catalog::integration_of(host, dir, iid)?;
    let account = integration.accounts().first()?.id.clone();
    let count = host.models().iter().filter(|m| m.provider() == pid).count();
    let detail = format!("{pid} · {}", crate::model_catalog::describe(status, count));
    let target = Target {
        server: host.server_key(),
        dir: dir.map(str::to_owned),
        pid: pid.to_owned(),
        integration: iid.to_owned(),
        credential: account,
    };
    let busy = host.catalogs().refreshing.as_ref();
    let label = if busy == Some(&target) {
        "Refreshing…"
    } else {
        "Refresh models"
    };
    Some(
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .px(8.0)
            .py(4.0)
            .child(
                text(detail.clone())
                    .font(UI)
                    .color(p.muted)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .truncate()
                    .help_when_truncated(detail)
                    .help_above(),
            )
            .child(
                button(label, ButtonVariant::Neutral)
                    .disabled(busy.is_some() || !host.can_write())
                    .on_press(move |h: &mut H, tx: &mut Tx| {
                        if h.catalogs().refreshing.is_some()
                            || !h.can_write()
                            || !current(h, &target)
                        {
                            return;
                        }
                        h.catalogs_mut().refreshing = Some(target.clone());
                        h.spawn_job(ConnectJob::Server {
                            delay: std::time::Duration::ZERO,
                            request: ConnectRequest::Discover(Box::new(target.clone())),
                        });
                        tx.instant();
                    })
                    .build(&kit(p))
                    .key(format!("refresh-models-{pid}")),
            ),
    )
}

pub fn execute(server: &Server, t: &Target) -> Discovery {
    let dir = t.dir.as_deref();
    let verify = || {
        let integration = server
            .integration(&t.integration, dir)
            .map_err(|_| "Could not verify the active account.")?;
        if !integration
            .accounts()
            .first()
            .is_some_and(|a| a.id == t.credential)
        {
            return Err("Account changed. Refresh providers first.");
        }
        Ok(())
    };
    verify()?;
    let id = &t.pid;
    if id.is_empty()
        || id == "."
        || id == ".."
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    {
        return Err("Unsupported provider ID.");
    }
    let path = format!("/api/provider/{id}/refresh{}", location_query(dir));
    let ok = server
        .call("POST", &path, Some(serde_json::json!({})))
        .is_ok();
    let read = catalog::fetch_provider_models(server, dir);
    verify()?;
    if read.providers.is_none() || read.models.is_none() {
        return Err("Could not reload models. The previous list is still available.");
    }
    Ok((ok, read))
}

pub fn apply(host: &mut dyn ConnectHost, target: Target, result: Discovery, tx: &mut Tx) {
    if host.catalogs().refreshing.as_ref() != Some(&target) {
        return;
    }
    host.catalogs_mut().refreshing = None;
    tx.instant();
    if !current(host, &target) {
        return;
    }
    match result {
        Err(error) => host.toast_fail("Providers".into(), error.into()),
        Ok((ok, mut read)) => {
            if !ok {
                read.models = None;
            }
            let loaded = catalog::apply_provider_models(host, target.dir.as_deref(), read, tx);
            if loaded && ok {
                host.toast_succeed("Providers".into(), "Models refreshed.".into())
            } else {
                host.toast_fail(
                    "Providers".into(),
                    "Discovery failed. Showing the last available list.".into(),
                )
            }
        }
    }
}
