//! 1:1 port of `packages/app/src/servers/connect/method.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectMethod {
    Link,
    Password,
}

impl ConnectMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Password => "password",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_connect_method_literals() {
        assert_eq!(ConnectMethod::Link.as_str(), "link");
        assert_eq!(ConnectMethod::Password.as_str(), "password");

        assert_eq!(
            serde_json::to_string(&ConnectMethod::Link).unwrap(),
            "\"link\""
        );
        assert_eq!(
            serde_json::to_string(&ConnectMethod::Password).unwrap(),
            "\"password\""
        );
        assert_eq!(
            serde_json::from_str::<ConnectMethod>("\"link\"").unwrap(),
            ConnectMethod::Link
        );
        assert_eq!(
            serde_json::from_str::<ConnectMethod>("\"password\"").unwrap(),
            ConnectMethod::Password
        );
    }
}
