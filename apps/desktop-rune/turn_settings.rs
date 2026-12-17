//! Session delivery, permissions and System One share the native workbench dialog.
use super::*;
use crate::pickers::PickerHost as _;
use crate::settings::FollowUp;

#[derive(Clone)]
pub(super) enum Choice {
    Follow(bool),
    Permissions(bool),
    ConfirmPermissions(bool),
    Mode(&'static str),
    Discover(Value, Value),
    Review(Value, Value),
    Verify(Value, Value, Option<Value>),
    Back,
}

fn row(label: impl Into<String>, hint: impl Into<String>, choice: Choice) -> Item {
    item(label, hint, Action::Turn(choice))
}

fn menu(s: &App, status: &Value, session: bool) -> Vec<Item> {
    let queued = s.settings.follow_up == FollowUp::Queue;
    let auto = s.auto_accepting();
    let mut items = vec![
        row(
            if queued { "Queue · default" } else { "Queue" },
            "Wait for the current turn to finish",
            Choice::Follow(true),
        ),
        row(
            if !queued { "Steer · default" } else { "Steer" },
            "Send a correction to the current turn",
            Choice::Follow(false),
        ),
        row(
            if auto {
                "Auto-accept · change to Ask first"
            } else {
                "Ask first · review permissions"
            },
            "Review before changing permission behavior",
            Choice::Permissions(auto),
        ),
    ];
    if session && status["effective"]["reasoning"].is_string() {
        for (id, label) in [
            ("default", "Use default"),
            ("single", "Single"),
            ("observe", "Observe"),
            ("dual", "Dual"),
        ] {
            let active = if status["effective"]["source"] == "session" {
                status["effective"]["reasoning"] == id
            } else {
                id == "default"
            };
            items.push(row(
                if active {
                    format!("{label} · selected")
                } else {
                    label.to_string()
                },
                "Reasoning for this session only",
                Choice::Mode(id),
            ));
        }
    }
    let settings = &status["settings"];
    for (name, c) in reasoning_setup::connections(status) {
        items.push(row(
            format!("Discover models · {name}"),
            "Load System One models from this saved connection",
            Choice::Discover(settings.clone(), c),
        ))
    }
    if status["settings"].is_object() && reasoning_setup::connections(status).is_empty() {
        items.push(item(
            "System One needs a saved connection",
            "Open Settings → Providers to connect an evaluator.",
            Action::Info,
        ))
    }
    items
}

pub(super) fn run(s: &mut App, choice: Choice, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if !d.current(s) || d.busy {
        return;
    }
    let session = d
        .session
        .clone()
        .filter(|id| valid_id(id) && id.starts_with("ses_"));
    let origin = d.server.clone();
    let write = s.can_write();
    let mut note = String::new();
    match choice {
        Choice::Follow(queue) => {
            s.change_settings(|v| {
                v.follow_up = if queue {
                    FollowUp::Queue
                } else {
                    FollowUp::Steer
                }
            });
            note = "Follow-up preference saved. Ctrl+Enter uses the other delivery.".into()
        }
        Choice::Permissions(was) => {
            let d = edit(s).unwrap();
            d.input = TextEdit::new("");
            d.replace(
                vec![
                    row("Cancel", "Keep current permissions", Choice::Back),
                    row(
                        if was {
                            "Ask first"
                        } else {
                            "Enable auto-accept"
                        },
                        "This changes how the desktop handles permission requests.",
                        Choice::ConfirmPermissions(was),
                    ),
                ],
                "Confirm permission preference",
            );
            tx.instant();
            return;
        }
        Choice::ConfirmPermissions(was) => {
            if s.auto_accepting() == was {
                s.toggle_auto_accept(tx)
            }
        }
        Choice::Review(ref before, ref candidate) => {
            let mut choices = vec![
                row("Back", "Keep saved settings", Choice::Back),
                row(
                    "Verify and save",
                    "Keep the current System Two model and defaults.",
                    Choice::Verify(before.clone(), candidate.clone(), None),
                ),
            ];
            let model = s.selection().model;
            if !model.id.is_empty() && !model.provider.is_empty() {
                choices.push(row(
                    format!("Verify and enable with {} · {}", model.id, model.provider),
                    "Set the selected model as System Two for this server.",
                    Choice::Verify(
                        before.clone(),
                        candidate.clone(),
                        Some(json!({"id":model.id,"providerID":model.provider})),
                    ),
                ));
            }
            let d = edit(s).unwrap();
            d.input = TextEdit::new("");
            d.replace(
                choices,
                format!(
                    "System One · {} · {}",
                    value(candidate, "transport"),
                    value(candidate, "model")
                ),
            );
            tx.instant();
            return;
        }
        Choice::Mode(_) | Choice::Verify(..) if !write => {
            edit(s).unwrap().note = "This server is read-only.".into();
            tx.instant();
            return;
        }
        _ => {}
    }
    let request = Arc::new(());
    let d = edit(s).unwrap();
    d.request = request.clone();
    d.busy = true;
    d.note = "Loading composer settings…".into();
    d.input = TextEdit::new("");
    d.input.focused = true;
    tx.focus(SEARCH, true);
    tx.instant();
    s.job(move |server|{
        let path=match &session {
            Some(id)=>format!("/api/experimental/intelligence?sessionID={id}"),
            None=>"/api/experimental/intelligence".to_owned(),
        };
        let mut choices=None;
        let mut status=Value::Null;
        if same_server(server,&origin){
            let read=||server.get_within(&path,Duration::from_secs(10)).unwrap_or(Value::Null);
            let root="/api/experimental/intelligence";
            match choice {
                Choice::Mode(mode)=>{
                    if let Some(id)=&session {
                        let body=json!({"reasoning":(mode!="default").then_some(mode)});
                    note=if server.call("PUT",&format!("{root}/session/{id}"),Some(body)).is_ok(){
                        "Session reasoning saved."
                    }else if matches!(mode,"observe" | "dual"){
                        "Could not change reasoning. Check System One and System Two in Settings."
                    }else{"Could not change session reasoning."}.into();
                    }
                }
                Choice::Discover(before,c)=>{
                    let response=server.call("POST",&format!("{root}/models"),Some(json!({"evaluator":c})));
                    let mut items=Vec::new();
                    if let Ok(v)=response {
                        for (name,candidate) in reasoning_setup::options(&c,&v){
                            items.push(row(name,"Review this evaluator",Choice::Review(before.clone(),candidate)))
                        }
                    }
                    note=if items.is_empty(){"No models returned. Check the saved connection."}else{"Choose a System One model."}.into();
                    items.push(row("Back","Composer settings",Choice::Back));
                    choices=Some(items);
                }
                Choice::Verify(before,candidate,principal)=>{
                    let check=server.call("POST",&format!("{root}/probe"),Some(json!({"evaluator":candidate}))).unwrap_or(Value::Null);
                    note=match reasoning_setup::verified_save(&before,&candidate,&check,principal.as_ref()) {
                        None=>"Verification failed. Settings unchanged.",
                        Some(_) if read()["settings"]!=before=>"Settings changed. Refresh and choose again.",
                        Some(body)=>if server.call("PUT",root,Some(body.clone())).is_err(){
                            "Save not confirmed. Refresh before retrying."
                        }else if read()["settings"] != body["settings"]{
                            "Saved settings differ. Review the active evaluator."
                        }else{"System One verified and saved."}
                    }.into()
                }
                _=>{}
            }
            if choices.is_none(){status=read()}
        }
        Box::new(move |s,tx|{
            if !dialog(s).is_some_and(|d| d.current(s) && Arc::ptr_eq(&request,&d.request)){return}
            if note.is_empty(){
                note=if status.is_null(){"Reasoning unavailable. Local preferences are still available.".to_owned()}
                    else if session.is_none(){"Start a conversation to override reasoning. Follow-up settings apply to this desktop.".to_owned()}
                    else{format!("Effective reasoning · {} · {}",value(&status["effective"],"reasoning"),value(&status["effective"],"source"))}
            }
            let items=choices.unwrap_or_else(||menu(s,&status,session.is_some()));
            let d=edit(s).unwrap();
            d.replace(items,note);
            tx.instant();
        })
    });
}
