//! 1:1 port of `packages/session-ui/src/components/markdown-mermaid.ts`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MermaidTheme {
    Default,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MermaidConfig {
    pub start_on_load: bool,
    pub security_level: &'static str,
    pub theme: MermaidTheme,
    pub flowchart_html_labels: bool,
}

impl MermaidConfig {
    pub fn for_color_scheme(color_scheme: Option<&str>) -> Self {
        Self {
            start_on_load: false,
            security_level: "strict",
            theme: if color_scheme == Some("light") {
                MermaidTheme::Default
            } else {
                MermaidTheme::Dark
            },
            flowchart_html_labels: false,
        }
    }
}

pub trait MermaidRenderer: Send + Sync {
    fn parse(&self, source: &str) -> BoxFuture<bool>;
    fn render(&self, id: &str, source: &str) -> BoxFuture<Option<String>>;
}

pub async fn render_mermaid_svg<R: MermaidRenderer + ?Sized>(
    renderer: &R,
    source: &str,
) -> Option<String> {
    if !renderer.parse(source).await {
        return None;
    }
    let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let id = format!("markdown-mermaid-{seq}");
    renderer.render(&id, source).await
}
