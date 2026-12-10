//! 1:1 port of `packages/app/src/runtime/server/image.ts`.

use crate::session::requests::websearch::AbortSignal;
use crate::util::path::{get_directory, get_filename};
use regex::Regex;
use std::future::Future;
use std::pin::Pin;
use std::sync::LazyLock;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

static DRIVE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z]:/").unwrap());
static UNC_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\\/]{2}").unwrap());
static SCHEME_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z\d+.-]*:").unwrap());
static EXT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.([^./]+)$").unwrap());

fn image_mime_for_ext(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpeg" | "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageBlob {
    pub bytes: Vec<u8>,
    pub mime_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileReadRequest {
    pub path: String,
    pub directory: String,
}

pub trait LocalFileReader<E>: Send + Sync {
    fn read_file(&self, req: FileReadRequest, signal: AbortSignal) -> BoxFuture<Result<Vec<u8>, E>>;
}

pub async fn read_local_image<E, R: LocalFileReader<E> + ?Sized>(
    api: &R,
    directory: &str,
    path: &str,
    signal: AbortSignal,
) -> Result<Option<ImageBlob>, E> {
    let drive = DRIVE_RE.is_match(path);
    if UNC_RE.is_match(path) || (!drive && SCHEME_RE.is_match(path)) {
        return Ok(None);
    }
    let ext = EXT_RE
        .captures(path)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_ascii_lowercase())
        .unwrap_or_default();
    let Some(mime_type) = image_mime_for_ext(&ext) else {
        return Ok(None);
    };
    let absolute = drive || path.starts_with('/');

    let req = FileReadRequest {
        path: if absolute {
            get_filename(Some(path))
        } else {
            path.to_string()
        },
        directory: if absolute {
            get_directory(Some(path))
        } else {
            directory.to_string()
        },
    };
    let bytes = api.read_file(req, signal).await?;
    Ok(Some(ImageBlob {
        bytes,
        mime_type: mime_type.to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::api::auth_token_from_credentials;
    use std::sync::{Arc, Mutex};
    use url::Url;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum MockError {
        Declared { tag: String, status: u16 },
        UnexpectedStatus(u16),
        Transport(String),
    }

    struct LoggedRequest {
        url: Url,
        authorization: String,
    }

    type Responder =
        Arc<dyn Fn(AbortSignal) -> BoxFuture<Result<Vec<u8>, MockError>> + Send + Sync>;

    struct MockReader {
        requests: Arc<Mutex<Vec<LoggedRequest>>>,
        responder: Responder,
    }

    fn encode_path_segments(path: &str) -> String {
        path.split('/')
            .map(|seg| {
                let mut out = String::new();
                for b in seg.bytes() {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                        out.push(b as char);
                    } else {
                        out.push_str(&format!("%{b:02X}"));
                    }
                }
                out
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    impl LocalFileReader<MockError> for MockReader {
        fn read_file(
            &self,
            req: FileReadRequest,
            signal: AbortSignal,
        ) -> BoxFuture<Result<Vec<u8>, MockError>> {
            let encoded = encode_path_segments(&req.path);
            let mut url =
                Url::parse(&format!("https://server.example:4096/api/fs/read/{encoded}")).unwrap();
            url.query_pairs_mut()
                .append_pair("location[directory]", &req.directory);
            let auth = format!("Basic {}", auth_token_from_credentials("secret"));
            self.requests.lock().unwrap().push(LoggedRequest {
                url,
                authorization: auth,
            });
            (self.responder)(signal)
        }
    }

    fn setup(responder: Responder) -> (MockReader, Arc<Mutex<Vec<LoggedRequest>>>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        (
            MockReader {
                requests: requests.clone(),
                responder,
            },
            requests,
        )
    }

    fn ok_bytes(bytes: Vec<u8>) -> Responder {
        Arc::new(move |_| {
            let bytes = bytes.clone();
            Box::pin(async move { Ok(bytes) })
        })
    }

    #[tokio::test]
    async fn reads_paths_with_the_correct_location_and_authentication() {
        let cases = [
            (
                "images/screen #1 + 50% ?.PNG",
                "/workspace/project",
                "images/screen%20%231%20%2B%2050%25%20%3F.PNG",
            ),
            (
                "C:/tmp/opencode/screen #1.png",
                "C:/tmp/opencode/",
                "screen%20%231.png",
            ),
            ("d:/screen.png", "d:/", "screen.png"),
            ("D:/charts/screen.png", "D:/charts/", "screen.png"),
            ("Z:/charts/screen.png", "Z:/charts/", "screen.png"),
            (
                "/tmp/opencode/screen #1.png",
                "/tmp/opencode/",
                "screen%20%231.png",
            ),
            ("/screen.png", "/", "screen.png"),
        ];

        for (path, directory, encoded) in cases {
            let (api, requests) = setup(ok_bytes(vec![0, 127, 255]));
            let blob = read_local_image(&api, "/workspace/project", path, AbortSignal::new())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(blob.mime_type, "image/png");
            assert_eq!(blob.bytes, vec![0, 127, 255]);
            let reqs = requests.lock().unwrap();
            assert_eq!(reqs.len(), 1);
            assert_eq!(
                reqs[0].url.origin().ascii_serialization(),
                "https://server.example:4096"
            );
            assert_eq!(reqs[0].url.path(), format!("/api/fs/read/{encoded}"));
            let params: Vec<(String, String)> = reqs[0]
                .url
                .query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            assert_eq!(
                params,
                vec![("location[directory]".to_string(), directory.to_string())]
            );
            assert_eq!(
                reqs[0].authorization,
                format!("Basic {}", auth_token_from_credentials("secret"))
            );
        }
    }

    #[tokio::test]
    async fn preserves_literal_percent_escapes_and_encodes_the_supplied_relative_location() {
        let (api, requests) = setup(ok_bytes(vec![1]));
        read_local_image(
            &api,
            "C:/project #1 + 50%",
            "images/literal%20name.png",
            AbortSignal::new(),
        )
        .await
        .unwrap();
        assert_eq!(
            requests.lock().unwrap()[0].url.as_str(),
            "https://server.example:4096/api/fs/read/images/literal%2520name.png?location%5Bdirectory%5D=C%3A%2Fproject+%231+%2B+50%25"
        );
    }

    #[tokio::test]
    async fn uses_the_mime_type_for_each_supported_extension() {
        let cases = [
            ("png", "image/png"),
            ("jpeg", "image/jpeg"),
            ("JPG", "image/jpeg"),
            ("gif", "image/gif"),
            ("webp", "image/webp"),
            ("SVG", "image/svg+xml"),
            ("avif", "image/avif"),
            ("bmp", "image/bmp"),
            ("ico", "image/x-icon"),
        ];
        for (ext, mime) in cases {
            let (api, _) = setup(ok_bytes(b"image bytes".to_vec()));
            let blob = read_local_image(&api, "/repo", &format!("image.{ext}"), AbortSignal::new())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(blob.mime_type, mime);
            assert_eq!(blob.bytes, b"image bytes");
        }
    }

    #[tokio::test]
    async fn does_not_request_unsupported_inputs() {
        let unsupported = [
            "https://example.com/image.png",
            "HTTP://example.com/image.png",
            "file:///tmp/image.png",
            "data:image/png;base64,image.png",
            "blob:https://example.com/image.png",
            "custom+scheme:image.png",
            "C:image.png",
            "//server/share/image.png",
            r"\\server\share\image.png",
            "//?/C:/image.png",
            "///server/share/image.png",
            "image.txt",
            "image.html",
            "image.constructor",
            "image.png.txt",
            "image",
            "images.png/image",
            "image.png/",
            "",
        ];
        for path in unsupported {
            let (api, requests) = setup(ok_bytes(vec![]));
            assert_eq!(
                read_local_image(&api, "/repo", path, AbortSignal::new())
                    .await
                    .unwrap(),
                None,
                "path: {path:?}"
            );
            assert!(requests.lock().unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn propagates_declared_unexpected_and_transport_errors_and_forwards_cancellation() {
        for (status, tag) in [
            (400, "RequestError"),
            (401, "RequestError"),
            (404, "FileNotFoundError"),
        ] {
            let (api, _) = setup(Arc::new(move |_| {
                let tag = tag.to_string();
                Box::pin(async move { Err(MockError::Declared { tag, status }) })
            }));
            assert_eq!(
                read_local_image(&api, "/repo", "image.png", AbortSignal::new()).await,
                Err(MockError::Declared {
                    tag: tag.to_string(),
                    status
                })
            );
        }

        let (api500, _) = setup(Arc::new(|_| {
            Box::pin(async { Err(MockError::UnexpectedStatus(500)) })
        }));
        assert_eq!(
            read_local_image(&api500, "/repo", "image.png", AbortSignal::new()).await,
            Err(MockError::UnexpectedStatus(500))
        );

        let (api_lost, _) = setup(Arc::new(|_| {
            Box::pin(async { Err(MockError::Transport("Connection lost".into())) })
        }));
        assert_eq!(
            read_local_image(&api_lost, "/repo", "image.png", AbortSignal::new()).await,
            Err(MockError::Transport("Connection lost".into()))
        );

        let (api_abort, _) = setup(Arc::new(|signal| {
            Box::pin(async move {
                signal.cancelled().await;
                Err(MockError::Transport("aborted".into()))
            })
        }));
        let signal = AbortSignal::new();
        let signal_ref = signal.clone();
        let fut = tokio::spawn(async move {
            read_local_image(&api_abort, "/repo", "image.png", signal_ref).await
        });
        tokio::task::yield_now().await;
        signal.abort();
        assert_eq!(
            fut.await.unwrap(),
            Err(MockError::Transport("aborted".into()))
        );
    }
}
