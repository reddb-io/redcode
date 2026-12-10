//! 1:1 port of `packages/app/src/home/sessions/open.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionClickInput {
    pub button: i32,
    pub mac: bool,
    pub meta: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

pub fn should_open_session_in_background(input: SessionClickInput) -> bool {
    if input.button == 1 {
        return true;
    }
    if input.button != 0 {
        return false;
    }
    if input.shift || input.alt {
        return false;
    }
    if input.mac {
        return input.meta && !input.ctrl;
    }
    input.ctrl && !input.meta
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLICK: SessionClickInput = SessionClickInput {
        button: 0,
        mac: true,
        meta: false,
        ctrl: false,
        shift: false,
        alt: false,
    };

    #[test]
    fn determines_when_clicks_open_a_session_in_the_background() {
        let cases = [
            (SessionClickInput { button: 1, ..CLICK }, true),
            (SessionClickInput { button: 2, ..CLICK }, false),
            (SessionClickInput { meta: true, ..CLICK }, true),
            (
                SessionClickInput {
                    mac: false,
                    ctrl: true,
                    ..CLICK
                },
                true,
            ),
            (
                SessionClickInput {
                    meta: true,
                    shift: true,
                    ..CLICK
                },
                false,
            ),
            (
                SessionClickInput {
                    mac: false,
                    ctrl: true,
                    alt: true,
                    ..CLICK
                },
                false,
            ),
            (
                SessionClickInput {
                    mac: false,
                    meta: true,
                    ..CLICK
                },
                false,
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(should_open_session_in_background(input), expected);
        }
    }
}
