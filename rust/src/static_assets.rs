#[cfg(feature = "desktop")]
use axum::body::Body;
#[cfg(feature = "desktop")]
use axum::http::{header, HeaderValue};
use axum::response::Response;

#[cfg(feature = "desktop")]
use include_dir::{include_dir, Dir};

/// The built SPA; the desktop shell serves it, the Android app does not.
#[cfg(feature = "desktop")]
pub static FRONTEND: Dir<'_> = include_dir!("../frontend/dist");

/// Returns the embedded file at `path`, or None when it does not exist.
pub fn get(path: &str) -> Option<Response> {
    #[cfg(feature = "desktop")]
    {
        let file = FRONTEND.get_file(path)?;
        let mime = mime_guess::from_path(file.path()).first_or_octet_stream();
        let mut res = Response::new(Body::from(file.contents()));
        res.headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_str(mime.as_ref()).ok()?);
        Some(res)
    }
    #[cfg(not(feature = "desktop"))]
    {
        let _ = path;
        None
    }
}
