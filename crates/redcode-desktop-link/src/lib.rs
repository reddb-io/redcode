//! Cross-client routes. Never execute a command or submit a prompt from a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Session(String),
    Draft {
        directory: Option<String>,
        prompt: Option<String>,
    },
    NewWindow,
    ConsoleReturn(String),
}

pub fn session_id(value: &str) -> bool {
    value.len() <= 256
        && !value.contains("..")
        && value.strip_prefix("ses").is_some_and(|tail| {
            !tail.is_empty()
                && tail
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
}

fn local_folder(value: &str) -> bool {
    let bytes = value.as_bytes();
    let absolute =
        (value.starts_with('/') && !value.starts_with("//") && !value.starts_with("/\\"))
            || (bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && matches!(bytes[2], b'/' | b'\\'));
    absolute && !value.chars().any(|c| c.is_control() || matches!(c, '\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{fffd}'))
        && !value.split(['/', '\\']).any(|s| s == "." || s == "..")
        && !(value.starts_with('/') && value.split(['/', '\\']).nth(1).is_some_and(|s| s.eq_ignore_ascii_case("net")))
}

pub fn parse(raw: &str) -> Option<Link> {
    let (scheme, tail) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("redcode")
        || raw.len() > 16384
        || raw.chars().any(|c| c.is_control() || c == '"')
    {
        return None;
    }
    let text = tail.split('#').next()?;
    let (route, query) = text.split_once('?').unwrap_or((text, ""));
    let get = |name: &str| {
        form_urlencoded::parse(query.as_bytes())
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    if let Some((host, id)) = route.split_once('/')
        && host.eq_ignore_ascii_case("session")
        && !id.is_empty()
    {
        return session_id(id).then(|| Link::Session(id.to_owned()));
    }
    let route = route.trim_end_matches('/').to_ascii_lowercase();
    match route.as_str() {
        "session" => get("id").filter(|id| session_id(id)).map(Link::Session),
        "new-window" => Some(Link::NewWindow),
        "console/authorized" => get("window")
            .filter(|id| !id.is_empty() && id.len() <= 256 && !id.chars().any(char::is_control))
            .map(Link::ConsoleReturn),
        "open" | "open-project" | "new-session" => {
            let directory = get(if route == "open" {
                "project"
            } else {
                "directory"
            });
            if directory.as_deref().is_some_and(|v| !local_folder(v))
                || (route != "new-session" && directory.is_none())
            {
                return None;
            }
            let prompt = if route == "new-session" && directory.is_some() {
                get("prompt").filter(|s| !s.is_empty() && !s.contains('\0'))
            } else {
                None
            };
            Some(Link::Draft { directory, prompt })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_clients_agree_on_routes() {
        for url in [
            "RedCode://session/ses_a-12",
            "redcode://session?id=ses_a-12",
        ] {
            assert_eq!(parse(url), Some(Link::Session("ses_a-12".into())));
        }
        assert_eq!(
            parse(
                "redcode://new-session?directory=D%3A%5CJo%C3%A3o+Silva&prompt=read%20%26%20explain"
            ),
            Some(Link::Draft {
                directory: Some("D:\\João Silva".into()),
                prompt: Some("read & explain".into())
            })
        );
        assert_eq!(
            parse("redcode://open?project=%2Ftmp%2Fdemo"),
            parse("redcode://open-project?directory=/tmp/demo")
        );
        assert_eq!(
            parse("redcode://console/authorized?window=abc%202"),
            Some(Link::ConsoleReturn("abc 2".into()))
        );
        assert_eq!(parse("redcode://new-window"), Some(Link::NewWindow));
        assert_eq!(
            parse("redcode://new-session"),
            Some(Link::Draft {
                directory: None,
                prompt: None
            })
        );
    }

    #[test]
    fn rejects_nonlocal_or_ambiguous_links() {
        for bad in [
            "file://session/ses_A",
            "redcode://session/ses../x",
            "redcode://session?id=--foo",
            "redcode://open?project=..",
            "redcode://open-project?directory=%5C%5Chost%5Cshare",
            "redcode://open?project=//host/x",
            "redcode://open?project=/net/shared",
            "redcode://open?project=/tmp/%2e%2e",
            "redcode://open?project=/tmp/%E2%80%AE",
            "redcode://console/authorized?window=%0a",
            "redcode://open-project?directory=relative",
            "redcode://session/ses_1\" --open",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
