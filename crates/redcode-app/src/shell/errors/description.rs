//! 1:1 port of `packages/app/src/shell/errors/description.ts`.

use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

pub fn error_description_key(error: &Value) -> &'static str {
    if error
        .as_object()
        .and_then(|obj| obj.get("localServerStartup"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        return "error.page.description.localServerStartup";
    }

    "error.page.description"
}

fn valid_http_status(value: &Value) -> Option<u16> {
    let num = value.as_f64()?;
    if num.is_finite() && num.fract() == 0.0 && (100.0..=599.0).contains(&num) {
        Some(num as u16)
    } else {
        None
    }
}

pub fn error_status(error: &Value) -> Option<u16> {
    let obj = error.as_object()?;

    for key in ["status", "statusCode"] {
        if let Some(status) = obj.get(key).and_then(valid_http_status) {
            return Some(status);
        }
    }

    obj.get("cause")
        .and_then(error_status)
        .or_else(|| obj.get("data").and_then(error_status))
}

/// Graph node representation for error objects that may contain cyclic `cause`/`data` links.
#[derive(Clone, Debug, Default)]
pub struct ErrorNode {
    pub status: Option<f64>,
    pub status_code: Option<f64>,
    pub cause: Option<Rc<RefCell<ErrorNode>>>,
    pub data: Option<Rc<RefCell<ErrorNode>>>,
}

pub fn error_status_node(error: &Rc<RefCell<ErrorNode>>) -> Option<u16> {
    let mut seen = HashSet::<usize>::new();

    fn visit(node: &Rc<RefCell<ErrorNode>>, seen: &mut HashSet<usize>) -> Option<u16> {
        let ptr = Rc::as_ptr(node) as usize;
        if !seen.insert(ptr) {
            return None;
        }
        let borrowed = node.borrow();
        for candidate in [borrowed.status, borrowed.status_code].into_iter().flatten() {
            if candidate.is_finite()
                && candidate.fract() == 0.0
                && (100.0..=599.0).contains(&candidate)
            {
                return Some(candidate as u16);
            }
        }
        let cause = borrowed.cause.clone();
        let data = borrowed.data.clone();
        drop(borrowed);
        cause
            .as_ref()
            .and_then(|c| visit(c, seen))
            .or_else(|| data.as_ref().and_then(|d| visit(d, seen)))
    }

    visit(error, &mut seen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn describes_local_server_startup_errors() {
        assert_eq!(
            error_description_key(&json!({
                "message": "migration failed",
                "localServerStartup": true
            })),
            "error.page.description.localServerStartup"
        );
    }

    #[test]
    fn uses_generic_description_for_other_errors() {
        assert_eq!(
            error_description_key(&json!({ "message": "unknown" })),
            "error.page.description"
        );
        assert_eq!(
            error_description_key(&json!({ "message": "unknown", "localServerStartup": false })),
            "error.page.description"
        );
    }

    #[test]
    fn finds_status_codes_in_an_error_cause_or_structured_data() {
        assert_eq!(
            error_status(&json!({
                "message": "UnexpectedStatus",
                "cause": { "status": 502 }
            })),
            Some(502)
        );
        assert_eq!(
            error_status(&json!({
                "name": "APIError",
                "data": { "statusCode": 401 }
            })),
            Some(401)
        );
    }

    #[test]
    fn ignores_invalid_and_circular_status_values() {
        let node = Rc::new(RefCell::new(ErrorNode {
            status: Some(99.0),
            status_code: None,
            cause: None,
            data: None,
        }));
        node.borrow_mut().cause = Some(Rc::clone(&node));
        assert_eq!(error_status_node(&node), None);
        // Break cycle so test does not leak memory
        node.borrow_mut().cause = None;

        assert_eq!(error_status(&json!({ "status": 99 })), None);
        assert_eq!(error_status(&json!({ "status": 600 })), None);
        assert_eq!(error_status(&json!({ "status": 200.5 })), None);
    }
}
