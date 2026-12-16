use super::*;
use redcode_desktop_link::Link;

impl RedcodeDesktop {
    /// Called once after a successful connection. A reconnect must not replay a link.
    pub(super) fn apply_link(&mut self, link: Link, window: &mut Window, cx: &mut Context<Self>) {
        match link {
            Link::Session(id) => {
                if self.sessions.iter().any(|s| s.id == id) {
                    self.select_session(id, window, cx);
                    return;
                }
                // Older sessions need not be in the first page.
                let generation = self.generation;
                let epoch = self.tab_memory.load_epoch;
                let client = self.client.clone();
                let task = self.runtime.spawn(async move { client.session_info(&id).await });
                cx.spawn_in(window, async move |owner, cx| {
                    let result = task.await;
                    let _ = owner.update_in(cx, |app, window, cx| {
                        if generation != app.generation || epoch != app.tab_memory.load_epoch {
                            return;
                        }
                        if let Ok(Ok(Some(session))) = result {
                            let id = session.id.clone();
                            if !app.sessions.iter().any(|s| s.id == id) {
                                app.sessions.push(session);
                            }
                            app.select_session(id, window, cx);
                        } else {
                            app.status_banner = Some("The linked session is unavailable on this server.".into());
                            cx.notify();
                        }
                    });
                }).detach();
            }
            Link::Draft { directory: Some(dir), prompt } => {
                let answer = window.prompt(
                    PromptLevel::Warning,
                    "Open this folder in Redcode?",
                    Some(&dir),
                    &["Open folder", "Cancel"],
                    cx,
                );
                let generation = self.generation;
                cx.spawn_in(window, async move |owner, cx| {
                    if answer.await.ok() != Some(0) {
                        return;
                    }
                    let _ = owner.update_in(cx, |app, window, cx| {
                        if app.generation != generation {
                            return;
                        }
                        app.select_draft_directory(dir, window, cx);
                        app.open_new_session_draft(window, cx);
                        if let Some(prompt) = prompt {
                            let previous = app.composer_input.read(cx).value().to_string();
                            let draft = if previous.is_empty() { prompt } else { format!("{previous}\n{prompt}") };
                            app.set_composer_text_and_focus(draft, window, cx);
                        }
                    });
                }).detach();
            }
            Link::Draft { directory: None, .. } => self.open_new_session_draft(window, cx),
            Link::NewWindow => (),
            Link::ConsoleReturn(_) => {
                self.status_banner = Some("Return to the Rune window that started sign-in.".into());
                cx.notify();
            }
        }
    }
}
