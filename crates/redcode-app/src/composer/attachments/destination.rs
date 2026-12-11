//! 1:1 port of `packages/app/src/composer/attachments/destination.ts`.

use crate::composer::adapter::{ComposerControls, ModelInputCapabilities};
use crate::composer::attachments::uploads::ProgressReporter;
use crate::runtime::persistence::uuid::uuid;
use crate::runtime::server::api::auth_token_from_credentials;
use crate::runtime::server::persistence::ServerHttpBase;
use crate::session::requests::websearch::AbortSignal;
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use url::Url;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Headless file payload mirroring the browser `File` properties read by composer attachments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentFile {
    pub name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
    /// Reported byte size; defaults to `bytes.len() as u64` in [`AttachmentFile::new`].
    pub size: u64,
}

impl AttachmentFile {
    pub fn new(
        name: impl Into<String>,
        mime_type: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> Self {
        let bytes = bytes.into();
        let size = bytes.len() as u64;
        Self {
            name: name.into(),
            mime_type: mime_type.into(),
            bytes,
            size,
        }
    }

    pub fn with_size(
        name: impl Into<String>,
        mime_type: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
        size: u64,
    ) -> Self {
        Self {
            name: name.into(),
            mime_type: mime_type.into(),
            bytes: bytes.into(),
            size,
        }
    }

    /// Returns a clamped byte subslice matching `File.prototype.slice(start, end)`.
    pub fn slice(&self, start: usize, end: usize) -> &[u8] {
        let len = self.bytes.len();
        let from = start.min(len);
        let to = end.min(len).max(from);
        &self.bytes[from..to]
    }
}

pub type UploadFileFn = Arc<
    dyn Fn(AttachmentFile, ProgressReporter, AbortSignal) -> BoxFuture<Result<String, String>>
        + Send
        + Sync,
>;

/// Where a prompt is headed: the model that reads it and the server that runs its tools.
#[derive(Clone)]
pub struct AttachmentDestination {
    /// Input modalities the selected model reads natively.
    pub input: ModelInputCapabilities,
    /// The server shares the client's filesystem, so an attachment's source path resolves as-is.
    pub local: bool,
    /// Streams a file into the server's temporary directory and returns its absolute path there.
    pub upload: UploadFileFn,
}

/// Outbound upload request prepared for the server `/api/experimental/fs/write` endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadWriteRequest {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub file: AttachmentFile,
}

/// HTTP response returned by an upload write transport.
#[derive(Clone, Debug, PartialEq)]
pub struct UploadWriteResponse {
    pub status: u16,
    pub body: Value,
}

pub type ControlsAccessor = Arc<dyn Fn() -> ComposerControls + Send + Sync>;
pub type DirectoryAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type ServerTmpPathFn = Arc<dyn Fn(AbortSignal) -> BoxFuture<Result<String, String>> + Send + Sync>;
pub type UploadWriteTransportFn = Arc<
    dyn Fn(
            UploadWriteRequest,
            ProgressReporter,
            AbortSignal,
        ) -> BoxFuture<Result<UploadWriteResponse, String>>
        + Send
        + Sync,
>;
pub type DestinationAccessor = Arc<dyn Fn() -> AttachmentDestination + Send + Sync>;

/// Environment dependencies for [`use_attachment_destination`].
#[derive(Clone)]
pub struct AttachmentDestinationEnv {
    pub controls: ControlsAccessor,
    pub is_local: bool,
    pub http: ServerHttpBase,
    pub directory: DirectoryAccessor,
    pub server_tmp_path: ServerTmpPathFn,
    pub transport: UploadWriteTransportFn,
}

/// Builds the `/api/experimental/fs/write` URL targeting `{tmp}/uploads/{upload_id}/{filename}`.
pub fn build_upload_url(
    base_url: &str,
    directory: &str,
    tmp_path: &str,
    upload_id: &str,
    filename: &str,
) -> Result<String, String> {
    let mut url = Url::parse(base_url)
        .and_then(|base| base.join("/api/experimental/fs/write"))
        .map_err(|err| err.to_string())?;
    url.query_pairs_mut()
        .append_pair("location[directory]", directory)
        .append_pair("path", &format!("{tmp_path}/uploads/{upload_id}/{filename}"));
    Ok(url.to_string())
}

/// Builds request headers for raw binary upload, attaching Basic auth when a password is present.
pub fn build_upload_headers(password: Option<&str>) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert(
        "content-type".to_owned(),
        "application/octet-stream".to_owned(),
    );
    if let Some(pw) = password
        && !pw.is_empty()
    {
        headers.insert(
            "authorization".to_owned(),
            format!("Basic {}", auth_token_from_credentials(pw)),
        );
    }
    headers
}

/// Executes the streaming upload request and extracts the server-resolved path from `data.path`.
pub async fn write_upload(
    url: String,
    file: AttachmentFile,
    password: Option<&str>,
    report: ProgressReporter,
    signal: AbortSignal,
    transport: &UploadWriteTransportFn,
) -> Result<String, String> {
    if signal.is_aborted() {
        return Err("Upload aborted".to_owned());
    }
    let req = UploadWriteRequest {
        url,
        headers: build_upload_headers(password),
        file,
    };
    let response = transport(req, report, signal.clone()).await?;
    if signal.is_aborted() {
        return Err("Upload aborted".to_owned());
    }
    if response.status != 200 {
        return Err(format!("Upload failed with status {}", response.status));
    }
    response
        .body
        .get("data")
        .and_then(|data| data.get("path"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "Upload failed".to_owned())
}

/// Creates a reactive accessor resolving the current [`AttachmentDestination`].
pub fn use_attachment_destination(env: AttachmentDestinationEnv) -> DestinationAccessor {
    Arc::new(move || {
        let input = ((env.controls)().model.selection.current)()
            .map(|model| model.capabilities.input)
            .unwrap_or_default();
        let local = env.is_local;
        let http = env.http.clone();
        let directory = Arc::clone(&env.directory);
        let server_tmp_path = Arc::clone(&env.server_tmp_path);
        let transport = Arc::clone(&env.transport);

        let upload: UploadFileFn = Arc::new(move |file, report, signal| {
            let http = http.clone();
            let directory = Arc::clone(&directory);
            let server_tmp_path = Arc::clone(&server_tmp_path);
            let transport = Arc::clone(&transport);
            Box::pin(async move {
                let tmp = server_tmp_path(signal.clone()).await?;
                let dir = directory();
                let url = build_upload_url(&http.url, &dir, &tmp, &uuid(), &file.name)?;
                write_upload(
                    url,
                    file,
                    http.password.as_deref(),
                    report,
                    signal,
                    &transport,
                )
                .await
            })
        });

        AttachmentDestination {
            input,
            local,
            upload,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::adapter::{
        ComposerAgentControls, ComposerModelControls, ComposerModelSelection,
        ComposerSelectedModel, ComposerVariantSelection, ModelCapabilities,
    };
    use serde_json::json;
    use std::sync::Mutex;

    fn test_controls(input: Option<ModelInputCapabilities>) -> ControlsAccessor {
        Arc::new(move || ComposerControls {
            agents: ComposerAgentControls {
                available: Vec::new(),
                options: Vec::new(),
                color: Arc::new(|_| String::new()),
                current: "build".to_owned(),
                visible: true,
                select: Arc::new(|_| {}),
            },
            model: ComposerModelControls {
                selection: ComposerModelSelection {
                    ready: Arc::new(|| true),
                    current: Arc::new(move || {
                        input.map(|caps| ComposerSelectedModel {
                            id: "model-1".to_owned(),
                            provider_id: "provider-1".to_owned(),
                            connection: None,
                            capabilities: ModelCapabilities { input: caps },
                        })
                    }),
                    variant: ComposerVariantSelection {
                        current: Arc::new(|| None),
                        list: Arc::new(Vec::new),
                        set: Arc::new(|_| {}),
                    },
                    track_session_commit: None,
                },
                paid: false,
                loading: false,
            },
        })
    }

    #[test]
    fn builds_upload_url_and_auth_headers() {
        let url = build_upload_url(
            "http://127.0.0.1:4096",
            "/repo/worktree",
            "/tmp/redcode",
            "uid-1",
            "hello world.txt",
        )
        .unwrap();
        let parsed = Url::parse(&url).unwrap();
        assert_eq!(parsed.path(), "/api/experimental/fs/write");
        let params: BTreeMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(
            params.get("location[directory]").map(String::as_str),
            Some("/repo/worktree")
        );
        assert_eq!(
            params.get("path").map(String::as_str),
            Some("/tmp/redcode/uploads/uid-1/hello world.txt")
        );

        let no_auth = build_upload_headers(None);
        assert_eq!(
            no_auth.get("content-type").map(String::as_str),
            Some("application/octet-stream")
        );
        assert!(!no_auth.contains_key("authorization"));

        let with_auth = build_upload_headers(Some("secret"));
        let expected_auth = format!("Basic {}", auth_token_from_credentials("secret"));
        assert_eq!(
            with_auth.get("authorization").map(String::as_str),
            Some(expected_auth.as_str())
        );
    }

    #[tokio::test]
    async fn destination_resolves_capabilities_and_uploads_via_transport() {
        let seen_requests = Arc::new(Mutex::new(Vec::<UploadWriteRequest>::new()));
        let seen_ref = Arc::clone(&seen_requests);
        let reported = Arc::new(Mutex::new(Vec::<u64>::new()));
        let reported_ref = Arc::clone(&reported);

        let dest_fn = use_attachment_destination(AttachmentDestinationEnv {
            controls: test_controls(Some(ModelInputCapabilities {
                image: true,
                pdf: false,
            })),
            is_local: false,
            http: ServerHttpBase {
                url: "https://remote.example:8443".to_owned(),
                password: Some("pw".to_owned()),
            },
            directory: Arc::new(|| "/srv/project".to_owned()),
            server_tmp_path: Arc::new(|_| Box::pin(async { Ok("/var/tmp".to_owned()) })),
            transport: Arc::new(move |req, report, _signal| {
                let seen_ref = Arc::clone(&seen_ref);
                Box::pin(async move {
                    report(req.file.size);
                    seen_ref.lock().unwrap().push(req);
                    Ok(UploadWriteResponse {
                        status: 200,
                        body: json!({ "data": { "path": "/var/tmp/uploads/resolved/doc.bin" } }),
                    })
                })
            }),
        });

        let destination = dest_fn();
        assert_eq!(
            destination.input,
            ModelInputCapabilities {
                image: true,
                pdf: false,
            }
        );
        assert!(!destination.local);

        let path = (destination.upload)(
            AttachmentFile::new("doc.bin", "application/octet-stream", vec![1, 2, 3, 4]),
            Arc::new(move |loaded| reported_ref.lock().unwrap().push(loaded)),
            AbortSignal::new(),
        )
        .await
        .unwrap();

        assert_eq!(path, "/var/tmp/uploads/resolved/doc.bin");
        assert_eq!(*reported.lock().unwrap(), vec![4]);
        let reqs = seen_requests.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0].headers.contains_key("authorization"));
        assert!(reqs[0].url.contains("/api/experimental/fs/write"));
    }

    #[tokio::test]
    async fn destination_defaults_capabilities_when_no_model_and_reports_non_200_error() {
        let dest_fn = use_attachment_destination(AttachmentDestinationEnv {
            controls: test_controls(None),
            is_local: true,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            directory: Arc::new(|| "/repo".to_owned()),
            server_tmp_path: Arc::new(|_| Box::pin(async { Ok("/tmp".to_owned()) })),
            transport: Arc::new(|_req, _report, _signal| {
                Box::pin(async {
                    Ok(UploadWriteResponse {
                        status: 503,
                        body: json!({}),
                    })
                })
            }),
        });

        let destination = dest_fn();
        assert_eq!(destination.input, ModelInputCapabilities::default());
        assert!(destination.local);

        let err = (destination.upload)(
            AttachmentFile::new("fail.bin", "application/octet-stream", vec![0]),
            Arc::new(|_| {}),
            AbortSignal::new(),
        )
        .await
        .unwrap_err();
        assert_eq!(err, "Upload failed with status 503");
    }
}
