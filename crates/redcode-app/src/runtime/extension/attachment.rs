//! 1:1 port of `packages/app/src/runtime/extension/attachment.ts`.
//!
//! Separate from `host_apis.rs` so session code such as side panels can read the
//! extension attachment context without loading or depending on `HostApis` internals.

use crate::runtime::extension::host_apis;
use anyhow::{Result, bail};
use std::cell::RefCell;

/// Handle returned by [`host_apis::create_extension_attachment`].
pub type ExtensionAttachment = host_apis::ExtensionAttachment;

/// Context provider carrying an optional [`ExtensionAttachment`] (`ExtensionAttachmentProvider`).
pub type ExtensionAttachmentProvider = host_apis::ExtensionAttachmentProvider;

const UNAVAILABLE_MESSAGE: &str = "Extension attachment is unavailable";

thread_local! {
    static CURRENT_ATTACHMENT: RefCell<Option<ExtensionAttachment>> = const { RefCell::new(None) };
}

struct AttachmentScopeGuard {
    previous: Option<ExtensionAttachment>,
}

impl Drop for AttachmentScopeGuard {
    fn drop(&mut self) {
        CURRENT_ATTACHMENT.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

/// Runs `body` with `attachment` installed as the ambient extension attachment provider
/// (`<ExtensionAttachmentProvider value={attachment}>`), restoring any outer attachment on exit.
pub fn with_extension_attachment<R>(
    attachment: Option<ExtensionAttachment>,
    body: impl FnOnce() -> R,
) -> R {
    let previous =
        CURRENT_ATTACHMENT.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), attachment));
    let _guard = AttachmentScopeGuard { previous };
    body()
}

/// Runs `body` using the attachment stored in `provider` (or none if absent) as the ambient
/// context, mirroring `<ExtensionAttachmentProvider value={...}>`.
pub fn provide_extension_attachment<R>(
    provider: &ExtensionAttachmentProvider,
    body: impl FnOnce() -> R,
) -> R {
    with_extension_attachment(use_extension_attachment(provider).ok(), body)
}

/// Reads the ambient [`ExtensionAttachment`] installed by [`with_extension_attachment`] or
/// [`provide_extension_attachment`], failing with `"Extension attachment is unavailable"` when
/// none is active.
pub fn current_extension_attachment() -> Result<ExtensionAttachment> {
    CURRENT_ATTACHMENT.with(|slot| match slot.borrow().as_ref() {
        Some(value) => Ok(value.clone()),
        None => bail!("{UNAVAILABLE_MESSAGE}"),
    })
}

/// Reads the attachment from [`ExtensionAttachmentProvider`], failing with
/// `"Extension attachment is unavailable"` when absent (`useExtensionAttachment`).
pub fn use_extension_attachment(
    provider: &ExtensionAttachmentProvider,
) -> Result<ExtensionAttachment> {
    host_apis::use_extension_attachment(provider)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::MountedSession;
    use crate::runtime::extension::host_apis::{create_extension_attachment, create_host_apis};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn provider_returns_attachment_when_present_and_errors_when_absent() {
        let missing = ExtensionAttachmentProvider::default();
        let err = use_extension_attachment(&missing)
            .err()
            .expect("missing provider must fail");
        assert_eq!(err.to_string(), "Extension attachment is unavailable");

        let attachment = create_extension_attachment(create_host_apis(false));
        let _unmount = attachment.mount(MountedSession {
            key: "session-1".to_owned(),
        });
        let provider = ExtensionAttachmentProvider::new(attachment);
        let resolved = use_extension_attachment(&provider).expect("provider should resolve");
        assert_eq!(
            resolved.current().map(|s| s.key),
            Some("session-1".to_owned())
        );

        provide_extension_attachment(&provider, || {
            assert_eq!(
                current_extension_attachment()
                    .unwrap()
                    .current()
                    .map(|s| s.key),
                Some("session-1".to_owned())
            );
        });
        assert!(current_extension_attachment().is_err());

        provide_extension_attachment(&missing, || {
            assert_eq!(
                current_extension_attachment()
                    .err()
                    .expect("empty provider must fail")
                    .to_string(),
                "Extension attachment is unavailable"
            );
        });
    }

    #[test]
    fn scoped_provider_nests_and_restores_ambient_attachment() {
        assert_eq!(
            current_extension_attachment()
                .err()
                .expect("outside provider must fail")
                .to_string(),
            "Extension attachment is unavailable"
        );

        let outer = create_extension_attachment(create_host_apis(false));
        let _outer_mount = outer.mount(MountedSession {
            key: "outer".to_owned(),
        });
        let inner = create_extension_attachment(create_host_apis(true));
        let _inner_mount = inner.mount(MountedSession {
            key: "inner".to_owned(),
        });

        with_extension_attachment(Some(outer), || {
            assert_eq!(
                current_extension_attachment()
                    .unwrap()
                    .current()
                    .map(|s| s.key),
                Some("outer".to_owned())
            );

            with_extension_attachment(Some(inner), || {
                assert_eq!(
                    current_extension_attachment()
                        .unwrap()
                        .current()
                        .map(|s| s.key),
                    Some("inner".to_owned())
                );
            });

            // Inner scope exited: outer attachment is restored.
            assert_eq!(
                current_extension_attachment()
                    .unwrap()
                    .current()
                    .map(|s| s.key),
                Some("outer".to_owned())
            );

            // Clearing inside a nested scope hides the outer attachment until exit.
            with_extension_attachment(None, || {
                assert!(current_extension_attachment().is_err());
            });
            assert!(current_extension_attachment().is_ok());

            // Unwinding inside a nested scope still restores the outer attachment.
            let panicked = catch_unwind(AssertUnwindSafe(|| {
                with_extension_attachment(None, || {
                    panic!("simulated unwind");
                });
            }));
            assert!(panicked.is_err());
            assert_eq!(
                current_extension_attachment()
                    .unwrap()
                    .current()
                    .map(|s| s.key),
                Some("outer".to_owned())
            );
        });

        assert!(current_extension_attachment().is_err());
    }
}
