//! Presentation belongs to the draft. Rebuild the wire request only at submission.
use crate::{
    app::{RedcodeDesktop, SessionComposerDraft},
    composer::{ComposerCommentChip, serialize_prompt_with_comments},
    turn_context::{comment_file, display, range},
};
use redcode_client::{PromptAttachment, RedcodeClient};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct ContextData {
    refs: Vec<Reference>,
    notes: BTreeMap<String, Value>,
    // Keep original server URIs when a saved review is reopened in another directory.
    review_files: BTreeMap<String, Value>,
    paths: Vec<Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Reference {
    group: String,
    item: Value,
    // The occurrence, not just the label, disambiguates repeated @ references.
    occurrence: usize,
    attachment: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SavedContext {
    files: Vec<PromptAttachment>,
    comments: Vec<ComposerCommentChip>,
    data: ContextData,
    selection: Option<std::ops::Range<usize>>,
}
impl SavedContext {
    pub fn from_draft(d: &SessionComposerDraft) -> Option<Self> {
        let d = d.queue_edit.as_ref().map_or(d, |(_, d)| d.as_ref());
        Self::snapshot(&d.attachments, &d.comments, &d.context, d.selection.clone())
    }
    fn snapshot(
        files: &[PromptAttachment],
        comments: &[ComposerCommentChip],
        data: &ContextData,
        selection: Option<std::ops::Range<usize>>,
    ) -> Option<Self> {
        if files.is_empty()
            && comments.is_empty()
            && data.refs.is_empty()
            && data.paths.is_empty()
            && selection.as_ref().is_none_or(|s| s.is_empty())
        {
            return None;
        }
        let mut data = data.clone();
        data.notes
            .retain(|id, _| comments.iter().any(|c| &c.id == id));
        data.review_files
            .retain(|id, _| data.notes.contains_key(id));
        Some(Self {
            files: files.to_vec(),
            comments: comments.to_vec(),
            data,
            selection,
        })
    }
    pub fn load(self, d: &mut SessionComposerDraft) {
        d.attachments = self.files;
        d.comments = self.comments;
        d.context = self.data;
        d.selection = self.selection;
    }
}

fn each<'a>(p: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    p[key].as_array().into_iter().flatten()
}

pub(crate) fn file_uri(file: &Value) -> Option<String> {
    if let Some(uri) = file
        .pointer("/source/uri")
        .or_else(|| file.get("uri"))
        .and_then(Value::as_str)
    {
        if ["file:///", "data:", "media:"]
            .iter()
            .any(|prefix| uri.starts_with(prefix))
        {
            return Some(uri.to_owned());
        }
        return None;
    }
    Some(format!(
        "data:{};base64,{}",
        file["mime"].as_str()?,
        file["data"].as_str()?
    ))
}

fn label(note: &Value) -> String {
    let name = note["path"]
        .as_str()
        .and_then(|p| p.rsplit(['/', '\\']).next())
        .or_else(|| note["label"].as_str())
        .unwrap_or("Quote");
    let s = &note["selection"];
    match (s["startLine"].as_u64(), s["endLine"].as_u64()) {
        (Some(a), Some(b)) if a != b => format!("{name}:{a}-{b}"),
        (Some(a), _) => format!("{name}:{a}"),
        _ => name.to_owned(),
    }
}
fn count_at(text: &str, needle: &str, start: usize) -> usize {
    text.get(..start)
        .map(|s| s.match_indices(needle).count())
        .unwrap_or(0)
}
fn relocate(text: &str, old: &Value, n: usize) -> Option<Value> {
    let label = old["text"].as_str().filter(|s| !s.is_empty())?;
    let (i, _) = text.match_indices(label).nth(n)?;
    let start = text[..i].encode_utf16().count();
    Some(json!({"text":label,"start":start,"end":start+label.encode_utf16().count()}))
}
impl SessionComposerDraft {
    pub(crate) fn append_payload(&mut self, p: &Value) {
        let display = display(p);
        if !display.trim().is_empty() {
            self.text.truncate(self.text.trim_end().len());
            if !self.text.is_empty() {
                self.text.push_str("\n\n")
            }
            self.text.push_str(display)
        }
        let offset = self.text.len().saturating_sub(display.len());
        self.selection = Some(self.text.len()..self.text.len());
        let meta = &p["metadata"];
        let comments = if meta["comments"].is_array() {
            &meta["comments"]
        } else {
            &p["comments"]
        };
        for n in comments.as_array().into_iter().flatten() {
            let mut index = self.context.notes.len();
            while self
                .context
                .notes
                .contains_key(&format!("restored-{index}"))
            {
                index += 1
            }
            let id = format!("restored-{index}");
            let chip = ComposerCommentChip {
                id: id.clone(),
                origin: n["origin"].as_str().unwrap_or("note").into(),
                label: label(n),
                comment: n["comment"]
                    .as_str()
                    .or_else(|| n["text"].as_str())
                    .unwrap_or_default()
                    .into(),
                path: n["path"].as_str().map(str::to_owned),
            };
            let mut durable = n.clone();
            if let Some(note) = durable.as_object_mut() {
                note.remove("live");
            }
            if chip.path.is_some() {
                let note = json!([n]);
                if let Some(file) = each(p, "files").find(|f| comment_file(f, &note))
                    && let Some(uri) = file_uri(file)
                {
                    let mut stored = json!({"uri":uri});
                    for key in ["mime", "name", "description"] {
                        if file[key].is_string() {
                            stored[key] = file[key].clone();
                        }
                    }
                    self.context.review_files.insert(id.clone(), stored);
                }
            }
            self.context.notes.insert(id, durable);
            self.comments.push(chip);
        }
        for k in ["files", "agents", "skills"] {
            for v in each(p, k) {
                let occurrence = range(display, &v["mention"])
                    .map(|r| count_at(&self.text, &display[r.clone()], offset + r.start))
                    .unwrap_or_default();
                let mut item = match k {
                    "agents" => json!({"name":v["name"]}),
                    "skills" if v["name"].is_string() => json!({"id":v["id"],"name":v["name"]}),
                    "skills" => json!({"id":v["id"]}),
                    _ => json!({}),
                };
                let mut attachment = None;
                if k == "files" {
                    if comment_file(v, comments) {
                        continue;
                    }
                    let Some(uri) = file_uri(v) else { continue };
                    let name = v["name"].as_str().unwrap_or("Attachment").to_owned();
                    if !self
                        .attachments
                        .iter()
                        .any(|a| a.path == uri && a.name == name)
                    {
                        self.attachments.push(PromptAttachment {
                            path: uri.clone(),
                            name,
                            mime: v["mime"].as_str().map(str::to_owned),
                        })
                    }
                    if v["mention"].is_null() && v["description"].is_null() {
                        continue;
                    }
                    if v["description"].is_string() {
                        item["description"] = v["description"].clone()
                    }
                    attachment = Some(uri)
                }
                if !v["mention"].is_null() {
                    item["mention"] = v["mention"].clone()
                }
                self.context.refs.push(Reference {
                    group: k.into(),
                    item,
                    occurrence,
                    attachment,
                });
            }
        }
        for v in each(meta, "attachments") {
            let Some(path) = v["path"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if !self.context.paths.iter().any(|old| old["path"] == path) {
                self.attachments.push(PromptAttachment {
                    path: path.into(),
                    name: v["name"]
                        .as_str()
                        .unwrap_or_else(|| path.rsplit(['/', '\\']).next().unwrap_or(path))
                        .into(),
                    mime: v["mime"].as_str().map(str::to_owned),
                });
                self.context.paths.push(v.clone());
            }
        }
    }
}

fn chip_note(chip: &ComposerCommentChip) -> Value {
    let mut n = json!({"origin":chip.origin,"comment":chip.comment});
    if let Some(path) = &chip.path {
        n["path"] = json!(path);
        if let Some((_, lines)) = chip.label.rsplit_once(":L") {
            let (a, b) = lines.split_once('-').unwrap_or((lines, lines));
            if let (Ok(start), Ok(end)) = (a.parse::<u32>(), b.parse::<u32>()) {
                n["selection"] = json!({"startLine":start,"endLine":end,"startChar":0,"endChar":0});
            }
        }
    } else {
        n["type"] = json!("note");
        n["label"] = json!(chip.label);
        n["subject"] = json!(chip.label);
        n["icon"] = json!("select-element")
    }
    n
}

impl ContextData {
    pub(crate) fn remove_file(&mut self, path: &str) {
        self.paths.retain(|a| a["path"] != path);
        self.refs.retain(|r| r.attachment.as_deref() != Some(path));
    }
    pub(crate) fn remove_comment(&mut self, id: &str) {
        self.notes.remove(id);
        self.review_files.remove(id);
    }
    pub(crate) fn is_path_reference(&self, path: &str) -> bool {
        self.paths.iter().any(|a| a["path"] == path)
    }
    pub(crate) fn build(
        &self,
        text: &str,
        attachments: &[PromptAttachment],
        comments: &[ComposerCommentChip],
        directory: &str,
    ) -> Value {
        let mut body = json!({"text":text});
        let mut files = Vec::new();
        for a in attachments {
            if self.is_path_reference(&a.path) {
                continue;
            }
            let mut input = RedcodeClient::prompt_file(a);
            if let Some(mime) = &a.mime {
                input["mime"] = json!(mime);
            }
            let mut referenced = false;
            for r in self
                .refs
                .iter()
                .filter(|r| r.attachment.as_ref() == Some(&a.path))
            {
                referenced = true;
                let mut f = input.clone();
                if r.item["description"].is_string() {
                    f["description"] = r.item["description"].clone()
                }
                if !r.item["mention"].is_null() {
                    let Some(m) = relocate(text, &r.item["mention"], r.occurrence) else {
                        if !a.path.starts_with("file:") {
                            files.push(input.clone())
                        }
                        continue;
                    };
                    f["mention"] = m;
                }
                if !files.contains(&f) {
                    files.push(f)
                }
            }
            if !referenced {
                files.push(input)
            }
        }
        for key in ["agents", "skills"] {
            let mut items = vec![];
            for r in self.refs.iter().filter(|r| r.group == key) {
                let mut item = r.item.clone();
                if !item["mention"].is_null() {
                    let Some(m) = relocate(text, &item["mention"], r.occurrence) else {
                        continue;
                    };
                    item["mention"] = m
                }
                items.push(item)
            }
            if !items.is_empty() {
                body[key] = json!(items)
            }
        }
        let mut quotes = vec![];
        let mut lines = vec![];
        if !text.is_empty() {
            lines.push(text.to_owned())
        }
        let mut paths: Vec<_> = self
            .paths
            .iter()
            .filter(|v| attachments.iter().any(|a| v["path"] == a.path))
            .cloned()
            .collect();
        for path in &mut paths {
            if let Some(name) = path["path"].as_str() {
                lines.push(format!("Attached file: `{name}`"))
            }
            if let Some(ms) = path["mentions"].as_array_mut() {
                let mut seen = BTreeMap::new();
                ms.retain_mut(|m| {
                    let n = seen
                        .entry(m["text"].as_str().unwrap_or("").to_owned())
                        .or_insert(0);
                    let adjusted = relocate(text, m, *n);
                    *n += 1;
                    if let Some(value) = adjusted {
                        *m = value;
                        true
                    } else {
                        false
                    }
                });
            }
        }
        let mut metadata = vec![];
        for c in comments {
            let mut n = self
                .notes
                .get(&c.id)
                .cloned()
                .unwrap_or_else(|| chip_note(c));
            if n["comment"].is_string() {
                n["comment"] = json!(c.comment)
            }
            if let Some(path) = &c.path {
                let sel = &n["selection"];
                let a = sel["startLine"].as_u64().unwrap_or(0);
                let b = sel["endLine"].as_u64().unwrap_or(a);
                let scope = if a == 0 {
                    "this file".into()
                } else if a == b {
                    format!("line {a}")
                } else {
                    format!("lines {} through {}", a.min(b), a.max(b))
                };
                lines.push(format!(
                    "The user made the following comment regarding {scope} of {path}: {}",
                    c.comment.trim()
                ));
                if let Some(file) = self.review_files.get(&c.id) {
                    if !files.iter().any(|f| f["uri"] == file["uri"]) {
                        files.push(file.clone());
                    }
                    metadata.push(n);
                    continue;
                }
                let full = if path.starts_with('/') || path.as_bytes().get(1) == Some(&b':') {
                    path.clone()
                } else {
                    format!("{}/{path}", directory.trim_end_matches(['/', '\\']))
                };
                let mut uri = RedcodeClient::prompt_file(&PromptAttachment {
                    path: full,
                    name: String::new(),
                    mime: None,
                })["uri"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                if a > 0 {
                    uri.push_str(&format!("?start={}&end={}", a.min(b), a.max(b)))
                }
                if !files.iter().any(|f| f["uri"] == uri) {
                    files.push(json!({"uri":uri,"mime":"text/plain","name":path.rsplit(['/', '\\']).next().unwrap_or("Context")}))
                }
            } else if let Some(quote) = n["text"].as_str() {
                quotes.push(
                    quote
                        .lines()
                        .map(|l| format!("> {l}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                if c.comment != quote && !c.comment.is_empty() {
                    lines.push(c.comment.clone())
                }
            } else if let Some(subject) = n["subject"].as_str() {
                lines.push(format!(
                    "The user made the following comment regarding {subject}: {}",
                    c.comment.trim()
                ));
            } else {
                lines.push(
                    serialize_prompt_with_comments("", std::slice::from_ref(c))
                        .trim()
                        .into(),
                );
            }
            metadata.push(n);
        }
        if !files.is_empty() {
            // Electron request.ts sends mentions, then context, then inline media.
            files.sort_by_key(|file| {
                if !file["mention"].is_null() {
                    0
                } else if file["uri"].as_str().is_some_and(|u| u.starts_with("file:")) {
                    1
                } else {
                    2
                }
            });
            body["files"] = Value::Array(files)
        }
        if !metadata.is_empty() || !paths.is_empty() {
            if !lines.is_empty() {
                quotes.push(lines.join("\n"))
            }
            body["text"] = json!(quotes.join("\n\n"));
            body["metadata"] = json!({"displayText":text,"comments":metadata,"attachments":paths});
        }
        body
    }
}

impl RedcodeDesktop {
    pub(super) fn context_snapshots(&self) -> BTreeMap<String, SavedContext> {
        let mut saved = BTreeMap::new();
        for (id, draft) in self
            .session_drafts
            .iter()
            .chain(std::iter::once((&String::new(), &self.tab_memory.untitled)))
        {
            if let Some(ctx) = SavedContext::from_draft(draft) {
                saved.insert(id.clone(), ctx);
            }
        }
        if let Some(ctx) = self.queue_edit.as_ref().map_or_else(
            || {
                SavedContext::snapshot(
                    &self.composer_attachments,
                    &self.composer_comments,
                    &self.composer_context,
                    None,
                )
            },
            |(_, draft)| SavedContext::from_draft(draft),
        ) {
            saved.insert(self.selected_session_id.clone().unwrap_or_default(), ctx);
        }
        saved
    }
    pub(super) fn load_contexts(&mut self, contexts: BTreeMap<String, SavedContext>) {
        for (id, ctx) in contexts {
            let draft = if id.is_empty() {
                &mut self.tab_memory.untitled
            } else {
                self.session_drafts.entry(id).or_default()
            };
            if draft.attachments.is_empty() && draft.comments.is_empty() {
                ctx.load(draft)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rebuild(d: &SessionComposerDraft) -> Value {
        d.context
            .build(&d.text, &d.attachments, &d.comments, "D:/work")
    }
    #[test]
    fn restore_mentions_with_a_draft_and_non_bmp_text() {
        let mut draft = SessionComposerDraft {
            text: "@ops".into(),
            ..Default::default()
        };
        draft.append_payload(&json!({
            "text":"🦀 @ops @ops @docs @file",
            "agents":[{"name":"ops","mention":{"start":3,"end":7,"text":"@ops"}},
              {"name":"ops","mention":{"start":8,"end":12,"text":"@ops"}}],
            "skills":[{"id":"k","name":"docs","mention":{"start":13,"end":18,"text":"@docs"}}],
            "files":[{"source":{"uri":"file:///D:/work/foo.txt?start=3&end=7"},"mime":"text/plain","name":"foo.txt","description":"Doc","mention":{"start":19,"end":24,"text":"@file"}}],
        }));
        let saved = serde_json::to_string(&SavedContext::from_draft(&draft).unwrap()).unwrap();
        let mut cold = SessionComposerDraft {
            text: draft.text.clone(),
            ..Default::default()
        };
        serde_json::from_str::<SavedContext>(&saved)
            .unwrap()
            .load(&mut cold);
        let body = rebuild(&cold);
        assert_eq!(body["agents"][0]["mention"]["start"], 9);
        assert_eq!(body["agents"][1]["mention"]["start"], 14);
        assert_eq!(body["skills"][0]["name"], "docs");
        assert_eq!(body["skills"][0]["mention"]["start"], 19);
        assert_eq!(body["files"][0]["description"], "Doc");
        assert_eq!(body["files"][0]["mention"]["start"], 25);
        cold.text = "Only text".into();
        assert_eq!(rebuild(&cold), json!({"text":"Only text"}));
    }
    #[test]
    fn comments_are_durable_and_not_generated_twice() {
        let mut d = SessionComposerDraft::default();
        let file = if cfg!(windows) {
            "D:/work/sample notes.md"
        } else {
            "/work/sample notes.md"
        };
        let uri = if cfg!(windows) {
            "file:///D:/work/sample%20notes.md?start=5&end=6"
        } else {
            "file:///work/sample%20notes.md?start=5&end=6"
        };
        d.append_payload(&json!({"text":"generated text","metadata":{"displayText":"","comments":[
            {"origin":"review","path":file,"comment":"verify lines","selection":{"startLine":5,"endLine":6},"preview":"hi"},
            {"type":"note","label":"Target","subject":"saved element","comment":"change color","live":{"subject":"stale reference"}}
        ]},"files":[{"uri":uri,"name":"sample notes.md"}]}));
        assert!(d.text.is_empty() && d.attachments.is_empty());
        let b = rebuild(&d);
        assert_eq!(b["metadata"]["displayText"], "");
        assert_eq!(b["metadata"]["comments"][0]["preview"], "hi");
        assert_eq!(b["files"].as_array().unwrap().len(), 1);
        assert_eq!(b["files"][0]["uri"], uri);
        d.attachments.push(PromptAttachment {
            path: "data:text/plain;base64,eA==".into(),
            name: "note.txt".into(),
            mime: None,
        });
        let with_inline = rebuild(&d);
        assert_eq!(with_inline["files"][0]["uri"], uri);
        assert_eq!(with_inline["files"][1]["name"], "note.txt");
        d.attachments.clear();
        assert_eq!(
            b["text"].as_str().unwrap().matches("verify lines").count(),
            1
        );
        assert!(
            b["text"]
                .as_str()
                .unwrap()
                .contains("saved element: change color")
        );
        assert!(!b.to_string().contains("stale reference"));
        d.comments.remove(0);
        assert!(rebuild(&d)["files"].is_null());
    }
    #[test]
    fn removing_a_reference_drops_the_metadata_and_model_line() {
        let mut d = SessionComposerDraft::default();
        d.append_payload(
            &json!({"text":"generated","metadata":{"displayText":"review","attachments":[
                {"name":"a.txt","mime":"text/plain","path":"/space/a.txt"}
            ]}}),
        );
        assert_eq!(d.attachments[0].name, "a.txt");
        let b = rebuild(&d);
        assert!(b["files"].is_null());
        assert_eq!(b["text"], "review\nAttached file: `/space/a.txt`");
        d.context.remove_file(&d.attachments.pop().unwrap().path);
        assert_eq!(rebuild(&d), json!({"text":"review"}));
    }
}
