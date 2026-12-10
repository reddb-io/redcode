//! 1:1 port of `packages/ui/src/context/helper.tsx`.

use anyhow::{Result, bail};

/// Host-independent typed context container mirroring `createSimpleContext`.
pub struct SimpleContext<T, P = ()> {
    name: &'static str,
    gate: bool,
    init: Box<dyn Fn(P) -> T>,
}

impl<T, P> SimpleContext<T, P> {
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn gate(&self) -> bool {
        self.gate
    }

    pub fn provide(&self, props: P) -> T {
        (self.init)(props)
    }

    pub fn require<'a>(&self, value: Option<&'a T>) -> Result<&'a T> {
        match value {
            Some(v) => Ok(v),
            None => bail!("{} context must be used within a context provider", self.name),
        }
    }
}

pub fn create_simple_context<T, P, F>(
    name: &'static str,
    gate: Option<bool>,
    init: F,
) -> SimpleContext<T, P>
where
    F: Fn(P) -> T + 'static,
{
    SimpleContext {
        name,
        gate: gate.unwrap_or(true),
        init: Box::new(init),
    }
}
