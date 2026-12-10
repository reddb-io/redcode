//! 1:1 port of `packages/app/src/runtime/persistence/base64.ts`.

use crate::util::encode::base64_decode;

pub fn decode64(value: Option<&str>) -> Option<String> {
    let value = value?;
    base64_decode(value).ok()
}
