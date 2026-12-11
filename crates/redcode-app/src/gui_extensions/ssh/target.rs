//! 1:1 port of `packages/gui-extensions/src/ssh/target.ts`.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionTargetInput {
    pub target: String,
    pub user: String,
    pub port: String,
    pub identity: String,
}

/// Build a connection command for the existing shell-free SSH parser.
/// Passwords belong to askpass, never this string.
pub fn connection_target(input: &ConnectionTargetInput) -> String {
    let quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
    let mut options: Vec<String> = Vec::new();

    let user = input.user.trim();
    if !user.is_empty() {
        options.push("-l".to_owned());
        options.push(quote(user));
    }

    let port = input.port.trim();
    if !port.is_empty() {
        options.push("-p".to_owned());
        options.push(quote(port));
    }

    let identity = input.identity.trim();
    if !identity.is_empty() {
        options.push("-o".to_owned());
        options.push("IdentitiesOnly=yes".to_owned());
        options.push("-i".to_owned());
        options.push(quote(identity));
    }

    if options.is_empty() {
        return input.target.clone();
    }

    let trimmed = input.target.trim();
    let stripped = strip_leading_ssh(trimmed);
    let mut parts = Vec::with_capacity(options.len() + 2);
    parts.push("ssh".to_owned());
    parts.extend(options);
    parts.push(stripped.to_owned());
    parts.join(" ")
}

fn strip_leading_ssh(value: &str) -> &str {
    let Some(after_ssh) = value.strip_prefix("ssh") else {
        return value;
    };
    let rest = after_ssh.trim_start();
    if rest.len() == after_ssh.len() {
        value
    } else {
        rest
    }
}
