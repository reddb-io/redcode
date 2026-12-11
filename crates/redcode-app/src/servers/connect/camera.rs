//! 1:1 port of `packages/app/src/servers/connect/camera.ts`.

use crate::runtime::platform::platform::PlatformKind;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraPermissionState {
    Granted,
    Prompt,
    Denied,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaDeviceInfo {
    pub kind: String,
}

pub type CameraPermissionFuture =
    Pin<Box<dyn Future<Output = Result<CameraPermissionState, String>> + Send>>;
pub type EnumerateDevicesFuture =
    Pin<Box<dyn Future<Output = Result<Vec<MediaDeviceInfo>, String>> + Send>>;

pub trait CameraEnvironment: Send + Sync {
    fn platform(&self) -> PlatformKind;
    fn is_secure_context(&self) -> bool;
    fn has_get_user_media(&self) -> bool;
    fn has_enumerate_devices(&self) -> bool;
    fn query_camera_permission(&self) -> Option<CameraPermissionFuture> {
        None
    }
    fn enumerate_devices(&self) -> EnumerateDevicesFuture;
}

pub struct CameraAvailability<E> {
    env: E,
    supported: bool,
    available: AtomicBool,
}

impl<E: CameraEnvironment> CameraAvailability<E> {
    pub fn supported(&self) -> bool {
        self.supported
    }

    pub fn available(&self) -> bool {
        self.available.load(Ordering::SeqCst)
    }

    pub async fn refetch(&self) -> bool {
        if !self.supported || !self.env.has_enumerate_devices() {
            self.available.store(false, Ordering::SeqCst);
            return false;
        }

        if let Some(permission_query) = self.env.query_camera_permission() {
            let denied = matches!(permission_query.await, Ok(CameraPermissionState::Denied));
            if denied {
                self.available.store(false, Ordering::SeqCst);
                return false;
            }
        }

        let found = self
            .env
            .enumerate_devices()
            .await
            .map(|devices| devices.iter().any(|device| device.kind == "videoinput"))
            .unwrap_or(false);

        self.available.store(found, Ordering::SeqCst);
        found
    }
}

pub fn create_camera_availability<E: CameraEnvironment>(env: E) -> CameraAvailability<E> {
    let supported =
        env.platform() == PlatformKind::Web && env.is_secure_context() && env.has_get_user_media();
    CameraAvailability {
        env,
        supported,
        available: AtomicBool::new(false),
    }
}

// Pages served over plain HTTP cannot open the camera. QR codes carry JSON, not a link, so the pasted link is the way in.
pub const fn camera_hint(is_secure_context: bool) -> &'static str {
    if is_secure_context {
        "server.connect.camera.unavailable"
    } else {
        "server.connect.camera.native"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeCameraEnv {
        platform: PlatformKind,
        secure: bool,
        get_user_media: bool,
        enumerate: bool,
        permission: Mutex<Option<Result<CameraPermissionState, String>>>,
        devices: Mutex<Result<Vec<MediaDeviceInfo>, String>>,
    }

    impl CameraEnvironment for FakeCameraEnv {
        fn platform(&self) -> PlatformKind {
            self.platform
        }

        fn is_secure_context(&self) -> bool {
            self.secure
        }

        fn has_get_user_media(&self) -> bool {
            self.get_user_media
        }

        fn has_enumerate_devices(&self) -> bool {
            self.enumerate
        }

        fn query_camera_permission(&self) -> Option<CameraPermissionFuture> {
            let result = self.permission.lock().unwrap().clone()?;
            Some(Box::pin(async move { result }))
        }

        fn enumerate_devices(&self) -> EnumerateDevicesFuture {
            let result = self.devices.lock().unwrap().clone();
            Box::pin(async move { result })
        }
    }

    #[test]
    fn camera_hint_reflects_secure_context() {
        assert_eq!(camera_hint(true), "server.connect.camera.unavailable");
        assert_eq!(camera_hint(false), "server.connect.camera.native");
    }

    #[tokio::test]
    async fn supported_requires_web_secure_context_and_get_user_media() {
        let desktop = create_camera_availability(FakeCameraEnv {
            platform: PlatformKind::Desktop,
            secure: true,
            get_user_media: true,
            enumerate: true,
            permission: Mutex::new(None),
            devices: Mutex::new(Ok(vec![MediaDeviceInfo {
                kind: "videoinput".to_owned(),
            }])),
        });
        assert!(!desktop.supported());
        assert!(!desktop.available());
        assert!(!desktop.refetch().await);

        let insecure = create_camera_availability(FakeCameraEnv {
            platform: PlatformKind::Web,
            secure: false,
            get_user_media: true,
            enumerate: true,
            permission: Mutex::new(None),
            devices: Mutex::new(Ok(vec![MediaDeviceInfo {
                kind: "videoinput".to_owned(),
            }])),
        });
        assert!(!insecure.supported());
        assert!(!insecure.refetch().await);
    }

    #[tokio::test]
    async fn refetch_checks_permission_and_videoinput_devices_with_error_fallbacks() {
        let cam = create_camera_availability(FakeCameraEnv {
            platform: PlatformKind::Web,
            secure: true,
            get_user_media: true,
            enumerate: true,
            permission: Mutex::new(Some(Ok(CameraPermissionState::Prompt))),
            devices: Mutex::new(Ok(vec![
                MediaDeviceInfo {
                    kind: "audioinput".to_owned(),
                },
                MediaDeviceInfo {
                    kind: "videoinput".to_owned(),
                },
            ])),
        });

        assert!(cam.supported());
        assert!(!cam.available());
        assert!(cam.refetch().await);
        assert!(cam.available());

        // Denied permission disables availability.
        *cam.env.permission.lock().unwrap() = Some(Ok(CameraPermissionState::Denied));
        assert!(!cam.refetch().await);
        assert!(!cam.available());

        // Permission query error falls back to not-denied and still checks devices.
        *cam.env.permission.lock().unwrap() = Some(Err("unsupported".to_owned()));
        assert!(cam.refetch().await);
        assert!(cam.available());

        // Device enumeration error or missing videoinput resolves to false.
        *cam.env.devices.lock().unwrap() = Err("failed".to_owned());
        assert!(!cam.refetch().await);
        assert!(!cam.available());

        *cam.env.devices.lock().unwrap() = Ok(vec![MediaDeviceInfo {
            kind: "audioinput".to_owned(),
        }]);
        assert!(!cam.refetch().await);
    }
}
