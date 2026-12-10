//! 1:1 port of `packages/app/src/composer/client-slash-command.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientSlashCommandType {
    Builtin,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientSlashCommand {
    pub id: String,
    pub trigger: String,
    pub arguments: bool,
    pub kind: ClientSlashCommandType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSlashCommand {
    pub name: String,
    pub input: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedClientSlashCommand {
    pub id: String,
    pub input: String,
}

pub fn parse_slash_command(text: &str) -> Option<ParsedSlashCommand> {
    let rest = text.strip_prefix('/')?;
    match rest.find(char::is_whitespace) {
        None => Some(ParsedSlashCommand {
            name: rest.to_string(),
            input: String::new(),
        }),
        Some(idx) => Some(ParsedSlashCommand {
            name: rest[..idx].to_string(),
            input: rest[idx..].trim().to_string(),
        }),
    }
}

pub fn parse_client_slash_command(
    options: &[ClientSlashCommand],
    text: &str,
) -> Option<ParsedClientSlashCommand> {
    let command = parse_slash_command(text)?;
    let option = options.iter().find(|item| {
        item.kind == ClientSlashCommandType::Builtin
            && item.arguments
            && item.trigger == command.name
    })?;
    Some(ParsedClientSlashCommand {
        id: option.id.clone(),
        input: command.input,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_client_argument_commands() {
        let options = [
            ClientSlashCommand {
                id: "btw.ask".to_string(),
                trigger: "btw".to_string(),
                arguments: true,
                kind: ClientSlashCommandType::Builtin,
            },
            ClientSlashCommand {
                id: "custom.btw".to_string(),
                trigger: "custom".to_string(),
                arguments: false,
                kind: ClientSlashCommandType::Custom,
            },
            ClientSlashCommand {
                id: "model.choose".to_string(),
                trigger: "model".to_string(),
                arguments: false,
                kind: ClientSlashCommandType::Builtin,
            },
        ];

        assert_eq!(
            parse_client_slash_command(&options, "/btw why this approach?"),
            Some(ParsedClientSlashCommand {
                id: "btw.ask".to_string(),
                input: "why this approach?".to_string(),
            })
        );
        assert_eq!(
            parse_client_slash_command(&options, "/btw\nwhy this approach?"),
            Some(ParsedClientSlashCommand {
                id: "btw.ask".to_string(),
                input: "why this approach?".to_string(),
            })
        );
        assert_eq!(
            parse_client_slash_command(&options, "/btw"),
            Some(ParsedClientSlashCommand {
                id: "btw.ask".to_string(),
                input: String::new(),
            })
        );
        for non_match in ["/btwx nope", "/custom nope", "/model opus", "ask /btw later"] {
            assert_eq!(
                parse_client_slash_command(&options, non_match),
                None,
                "expected None for {non_match}"
            );
        }
    }
}
