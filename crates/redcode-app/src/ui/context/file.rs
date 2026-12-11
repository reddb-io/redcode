//! 1:1 port of `packages/ui/src/context/file.tsx`.
//!
//! Host-independent context contract for providing a file viewer component;
//! visual rendering is owned by `apps/desktop-gpui` / `reddb-io-design-system-gpui` (Rule 6).

use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::Result;

pub const FILE_COMPONENT_CONTEXT_NAME: &str = "FileComponent";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileComponentProps<C> {
    pub component: C,
}

/// Builds the `SimpleContext` backing `FileComponentProvider` / `use_file_component`.
pub fn create_file_component_context<C: 'static>() -> SimpleContext<C, FileComponentProps<C>> {
    create_simple_context(
        FILE_COMPONENT_CONTEXT_NAME,
        None,
        |props: FileComponentProps<C>| props.component,
    )
}

/// Headless provider holding the active file component, mirroring `FileComponentProvider`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileComponentProvider<C> {
    component: C,
}

impl<C> FileComponentProvider<C> {
    pub fn new(component: C) -> Self {
        Self { component }
    }

    pub fn from_props(props: FileComponentProps<C>) -> Self {
        Self {
            component: props.component,
        }
    }

    pub fn component(&self) -> &C {
        &self.component
    }

    pub fn into_component(self) -> C {
        self.component
    }
}

/// Resolves the active file component from an optional provider, mirroring `useFileComponent`.
pub fn use_file_component<C: 'static>(
    provider: Option<&FileComponentProvider<C>>,
) -> Result<&C> {
    let ctx = create_file_component_context::<C>();
    ctx.require(provider.map(FileComponentProvider::component))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provides_and_resolves_file_component() {
        let ctx = create_file_component_context::<&'static str>();
        assert_eq!(ctx.name(), "FileComponent");
        assert!(ctx.gate());
        assert_eq!(
            ctx.provide(FileComponentProps {
                component: "code-viewer",
            }),
            "code-viewer"
        );

        let provider = FileComponentProvider::from_props(FileComponentProps {
            component: "code-viewer",
        });
        assert_eq!(use_file_component(Some(&provider)).unwrap(), &"code-viewer");
        assert_eq!(provider.into_component(), "code-viewer");
    }

    #[test]
    fn errors_when_used_outside_file_component_provider() {
        let err = use_file_component::<&'static str>(None).unwrap_err();
        assert_eq!(
            err.to_string(),
            "FileComponent context must be used within a context provider"
        );
    }
}
