//! Shared wire contracts for the two native Agents workspaces.
use serde_json::{Map, Value, json};
use std::{fs::OpenOptions, io::Write, path::PathBuf};

pub const FIELDS: [&str; 9] = [
    "Recipe ID",
    "Name",
    "Compose file",
    "Prepare (optional)",
    "Start",
    "Stop",
    "Validate",
    "Timeout (1–1800 seconds)",
    "Vault bindings (ENV=vault-name, …)",
];

#[derive(Clone)]
pub struct Recipe {
    pub directory: String,
    pub revision: u64,
    pub compose: bool,
    pub fields: [String; 9],
}

fn name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

impl Recipe {
    pub fn new(dir: &str) -> Self {
        let mut fields = [const { String::new() }; 9];
        fields[2] = "compose.yaml".into();
        fields[7] = "300".into();
        Self {
            directory: dir.into(),
            revision: 0,
            compose: false,
            fields,
        }
    }

    pub fn edit(dir: &str, row: &Value) -> Option<Self> {
        let mut draft = Self::new(dir);
        draft.revision = row["revision"].as_u64().filter(|r| *r > 0)?;
        draft.compose = match row["backend"].as_str()? {
            "compose" => true,
            "commands" => false,
            _ => return None,
        };
        for (i, key) in [
            "id",
            "name",
            "composeFile",
            "prepare",
            "start",
            "stop",
            "validate",
        ]
        .iter()
        .enumerate()
        {
            draft.fields[i] = row[*key].as_str()?.to_owned();
        }
        draft.fields[7] = row["timeoutSeconds"].as_u64()?.to_string();
        draft.fields[8] = row["secrets"]
            .as_object()?
            .iter()
            .map(|(key, v)| Some(format!("{key}={}", v.as_str()?)))
            .collect::<Option<Vec<_>>>()?
            .join(", ");
        Some(draft)
    }

    pub fn visible(&self, i: usize) -> bool {
        match i {
            0 => self.revision == 0,
            2 => self.compose,
            4 | 5 => !self.compose,
            _ => true,
        }
    }

    pub fn save(&self, values: &[&str]) -> Result<Value, &'static str> {
        let [
            id,
            title,
            file,
            prepare,
            start,
            stop,
            validate,
            seconds,
            bindings,
        ] = values
        else {
            return Err("Incomplete recipe.");
        };
        let id = if self.revision == 0 {
            id.trim()
        } else {
            &self.fields[0]
        };
        if self.directory.is_empty() || !name(id) || id.len() > 64 {
            return Err("Use 1–64 letters, digits, hyphens or underscores for the recipe ID.");
        }
        let title = title.trim();
        if title.is_empty() || title.encode_utf16().count() > 256 {
            return Err("Enter a name of up to 256 characters.");
        }
        let timeout = seconds
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|s| (1..=1800).contains(s))
            .ok_or("Timeout must be 1–1800 seconds.")?;
        if validate.trim().is_empty() {
            return Err("Add a validation command.");
        }
        if !self.compose && (start.trim().is_empty() || stop.trim().is_empty()) {
            return Err("Command recipes require start and stop commands.");
        }
        if [prepare, start, stop, validate]
            .iter()
            .any(|s| s.encode_utf16().count() > 8192)
        {
            return Err("Each command is limited to 8192 characters.");
        }
        let file = file.trim();
        if file.is_empty()
            || file.encode_utf16().count() > 256
            || (self.compose
                && (file.starts_with(['/', '\\'])
                    || file.as_bytes().get(1) == Some(&b':')
                    || file.split(['/', '\\']).any(|part| part == "..")))
        {
            return Err("Choose a relative Compose file inside this checkout.");
        }
        let mut secrets = Map::new();
        for pair in bindings.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (key, vault) = pair
                .split_once('=')
                .ok_or("Use comma-separated ENV=vault-name pairs.")?;
            let (key, vault) = (key.trim(), vault.trim());
            if !name(key)
                || key.contains('-')
                || key.as_bytes()[0].is_ascii_digit()
                || !name(vault)
                || vault.len() > 64
                || vault.starts_with('-')
                || vault.contains('_')
                || vault.bytes().any(|c| c.is_ascii_uppercase())
            {
                return Err(
                    "Use an environment variable and a lowercase Vault name. Never paste secret values.",
                );
            }
            if secrets.insert(key.to_owned(), json!(vault)).is_some() {
                return Err("Each environment variable may be bound only once.");
            }
        }
        Ok(
            json!({"directory":self.directory, "expectedRevision":self.revision, "definition":{
                "id":id,"name":title,"backend":if self.compose {"compose"} else {"commands"},"composeFile":file,
                "prepare":prepare,"start":start,"stop":stop,"validate":validate,"timeoutSeconds":timeout,"secrets":secrets
            }}),
        )
    }
}

pub const RECIPE_ACTIONS: [(&str, &str); 4] = [
    ("Validate", "validate"),
    ("Prepare", "prepare"),
    ("Start", "start"),
    ("Stop", "stop"),
];

pub fn restore(project: &str, root: &str, archive: &Value) -> Option<Value> {
    let reference = archive["reference"].as_str()?;
    if project.is_empty()
        || project == "global"
        || root.is_empty()
        || !name(reference.strip_prefix("refs/redcode/archives/")?)
        || archive["head"].as_str()?.is_empty()
    {
        return None;
    }
    Some(json!({"projectID":project,"from":root,"branch":reference}))
}

pub fn memory_path(worker: Option<&str>) -> Option<String> {
    match worker {
        Some(id) if name(id) => Some(format!("/api/workers/{id}/memory")),
        Some(_) => None,
        None => Some("/api/memory".into()),
    }
}

#[derive(Clone)]
pub struct Capture {
    pub label: &'static str,
    pub(crate) method: &'static str,
    pub(crate) path: String,
    pub(crate) payload: Option<Value>,
}

pub fn starts(worker: Option<&str>, process: Option<&Value>) -> Vec<Capture> {
    let Some(base) = memory_path(worker) else {
        return vec![];
    };
    let target = match process {
        None => json!({"kind":"server"}),
        Some(p) => match p["pid"]
            .as_u64()
            .filter(|pid| *pid > 0 && p["reason"] != "exited")
        {
            Some(pid) => json!({"kind":"process","pid":pid}),
            None => return vec![],
        },
    };
    [
        ("Samples", "samples"),
        ("CPU profile", "cpu"),
        ("Heap snapshot", "heap"),
    ]
    .into_iter()
    .filter(|(_, kind)| process.is_none() || *kind == "samples")
    .map(|(label, kind)| Capture {
        label,
        method: "POST",
        path: format!("{base}/captures"),
        payload: Some(json!({"kind":kind,"target":target})),
    })
    .collect()
}

pub fn controls(worker: Option<&str>, row: &Value) -> Vec<Capture> {
    let Some(base) = memory_path(worker) else {
        return vec![];
    };
    let Some(id) = row["id"].as_str().filter(|s| name(s)) else {
        return vec![];
    };
    let action = |label, method, tail: &str| Capture {
        label,
        method,
        path: format!("{base}/captures/{id}{tail}"),
        payload: None,
    };
    match row["state"].as_str() {
        Some("pending" | "running") => vec![action("Cancel capture", "DELETE", "/run")],
        Some("completed") => vec![
            action("Download", "GET", "/download"),
            action("Delete", "DELETE", ""),
        ],
        Some("failed" | "cancelled") => vec![action("Delete", "DELETE", "")],
        _ => vec![],
    }
}

// Never trust a remote filename. Repeated downloads must not overwrite local files.
pub fn save_capture(path: &str, kind: &str, bytes: &[u8]) -> Result<PathBuf, &'static str> {
    let id = path
        .strip_suffix("/download")
        .and_then(|p| p.rsplit('/').next())
        .filter(|s| name(s) && s.starts_with("cap_"))
        .ok_or("Invalid capture ID.")?;
    let ext = match kind {
        "heap" => "heapsnapshot",
        "cpu" => "cpuprofile",
        "samples" => "json",
        _ => return Err("Unknown capture type."),
    };
    if bytes.is_empty() {
        return Err("The capture is empty.");
    }
    let downloads = std::env::home_dir()
        .ok_or("Home directory unavailable.")?
        .join("Downloads");
    if !downloads.is_dir() {
        return Err("Downloads folder unavailable.");
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    for copy in 0..100 {
        let file = downloads.join(if copy == 0 {
            format!("{id}.{ext}")
        } else {
            format!("{id}-{copy}.{ext}")
        });
        let mut out = match options.open(&file) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("Cannot create a file in Downloads."),
        };
        if out.write_all(bytes).is_err() {
            drop(out);
            let _ = std::fs::remove_file(&file);
            return Err("Could not finish saving the capture.");
        }
        return Ok(file);
    }
    Err("Too many copies in Downloads.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_and_unedited_fields_survive_backend_switches() {
        let original = json!({"revision":4,"id":"dev","name":"Test","backend":"commands","composeFile":"nested/dev.yml","prepare":"echo ok\n","start":"start","stop":"stop","validate":"test","timeoutSeconds":42,"secrets":{"DB":"my-db"}});
        let mut r = Recipe::edit("/tmp/test", &original).unwrap();
        let mut values = r.fields.each_ref().map(String::as_str);
        values[0] = "different";
        values[1] = "Renamed";
        r.compose = true;
        let result = r.save(&values).unwrap();
        assert_eq!(result["expectedRevision"], 4);
        assert_eq!(result["definition"]["id"], "dev");
        assert_eq!(result["definition"]["backend"], "compose");
        for key in [
            "prepare",
            "start",
            "stop",
            "validate",
            "timeoutSeconds",
            "secrets",
            "composeFile",
        ] {
            assert_eq!(result["definition"][key], original[key]);
        }
        values[2] = "..\\escape";
        assert!(r.save(&values).is_err());
    }
    #[test]
    fn new_recipes_validate_before_submitting() {
        let recipe = Recipe::new("/repo");
        let mut v = [
            "dev",
            "Dev",
            "compose.yaml",
            "",
            "start",
            "stop",
            "test",
            "60",
            "DB=db-name",
        ];
        assert_eq!(recipe.save(&v).unwrap()["expectedRevision"], 0);
        for (i, value) in [
            (0, "a/b"),
            (4, " "),
            (6, ""),
            (7, "1801"),
            (8, "DB=a, DB=b"),
            (8, "DB=/file"),
        ] {
            let old = v[i];
            v[i] = value;
            assert!(recipe.save(&v).is_err());
            v[i] = old;
        }
    }
    #[test]
    fn restore_only_from_archive_ref() {
        let mut a = json!({"reference":"refs/redcode/archives/12-345","head":"abc"});
        assert_eq!(
            restore("p", "/repo", &a).unwrap(),
            json!({"projectID":"p","from":"/repo","branch":a["reference"]})
        );
        a["reference"] = json!("main");
        assert!(restore("p", "/repo", &a).is_none());
    }
    #[test]
    fn capture_controls_preserve_worker_and_target() {
        let w = Some("lab-one");
        assert_eq!(starts(None, None)[0].path, "/api/memory/captures");
        let ops = starts(w, Some(&json!({"pid":9})));
        assert_eq!(ops.len(), 1);
        assert_eq!(
            ops[0].payload.as_ref().unwrap()["target"],
            json!({"kind":"process","pid":9})
        );
        assert!(starts(Some("../wrong"), None).is_empty());
        assert!(starts(w, Some(&json!({"pid":9,"reason":"exited"}))).is_empty());
        let mut row = json!({"id":"cap_1","state":"pending"});
        assert_eq!(
            controls(w, &row)[0].path,
            "/api/workers/lab-one/memory/captures/cap_1/run"
        );
        row["state"] = json!("completed");
        let actions = controls(w, &row);
        assert_eq!(
            actions[0].path,
            "/api/workers/lab-one/memory/captures/cap_1/download"
        );
        assert_eq!(actions[1].method, "DELETE");
    }
}
