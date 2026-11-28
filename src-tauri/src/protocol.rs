//! `note-asset://` — serves images stored inside `.note` files to the webview.
//!
//! URL: `note-asset://localhost/<notebook-id>/<sha256>[?w=<px>]`
//! (`http://note-asset.localhost/...` on Windows). Both path segments are
//! strictly validated; anything else is a 400/404. Responses are immutable
//! (content-addressed) and sent with `nosniff` + a deny-all CSP.

use crate::state::AppState;
use notebook_app::BlobHash;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager};
use tracing::debug;

pub const SCHEME: &str = "note-asset";

/// `(notebook_id, hash, max_dim)` from the request URI.
pub fn parse(path: &str, query: Option<&str>) -> Option<(String, BlobHash, Option<u32>)> {
    let mut parts = path.trim_start_matches('/').split('/');
    let notebook = parts.next()?;
    let hash = parts.next()?;
    if parts.next().is_some() || notebook.len() != 36 || !notebook.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return None;
    }
    let hash = BlobHash::parse(hash).ok()?;
    let w = query
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("w=")))
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|w| (1..=100_000).contains(w));
    Some((notebook.to_owned(), hash, w))
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).unwrap_or_default()
}

/// Only the app's own page may read assets cross-origin (needed for "Copy image").
const ALLOWED_ORIGINS: &[&str] =
    &["http://tauri.localhost", "https://tauri.localhost", "tauri://localhost", "http://localhost:1420"];

pub async fn handle(app: &AppHandle, req: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|o| o.to_str().ok())
        .filter(|o| ALLOWED_ORIGINS.contains(o))
        .map(str::to_owned);
    let Some((nb, hash, w)) = parse(req.uri().path(), req.uri().query()) else {
        return status(StatusCode::BAD_REQUEST);
    };
    let Ok(actor) = app.state::<AppState>().notebook(&nb) else { return status(StatusCode::NOT_FOUND) };
    let served = actor.call(move |ctx| ctx.images.serve(&hash, w)).await;
    match served {
        Ok(Ok((mime, bytes))) => {
            debug!(bytes = bytes.len(), "asset served");
            let mut b = Response::builder().status(StatusCode::OK);
            if let Some(o) = origin {
                b = b.header(header::ACCESS_CONTROL_ALLOW_ORIGIN, o).header(header::VARY, "Origin");
            }
            b.header(header::CONTENT_TYPE, mime)
                .header(header::CACHE_CONTROL, "private, max-age=31536000, immutable")
                .header("X-Content-Type-Options", "nosniff")
                .header(header::CONTENT_SECURITY_POLICY, "default-src 'none'")
                .body(bytes)
                .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR))
        }
        Ok(Err(notebook_app::StoreError::NotFound(_))) => status(StatusCode::NOT_FOUND),
        _ => status(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const NB: &str = "01a220de-3b45-7564-bbe5-1d2206cbfe0d";

    #[test]
    fn sec_asset_urls_are_strictly_parsed() {
        let h = "ab".repeat(32);
        let (nb, hash, w) = parse(&format!("/{NB}/{h}"), Some("w=2048")).unwrap();
        assert_eq!((nb.as_str(), hash.as_str(), w), (NB, h.as_str(), Some(2048)));
        assert_eq!(parse(&format!("/{NB}/{h}"), None).unwrap().2, None);
        assert!(parse(&format!("/{NB}/../../{h}"), None).is_none());
        assert!(parse(&format!("/{NB}/{h}/extra"), None).is_none());
        assert!(parse(&format!("/..%2F/{h}"), None).is_none());
        assert!(parse(&format!("/{NB}/C:\\windows"), None).is_none());
        assert_eq!(parse(&format!("/{NB}/{h}"), Some("w=-5")).unwrap().2, None);
    }
}
