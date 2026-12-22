use super::*;
use axum::{
    http::{
        Uri,
        header::{CACHE_CONTROL, CONTENT_TYPE},
    },
    response::Html,
};
use tokio::fs;
const FAVICON: &str = include_str!("../../../../web/public/favicon.svg");
const FALLBACK: &str = "<!doctype html><link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\"><title>Workshop</title><h1>Workshop is ready</h1>";
pub async fn serve(State(app): State<App>, uri: Uri) -> Api<Response> {
    let path = uri.path();
    let missing = StatusCode::NOT_FOUND;
    if path.starts_with("/api/") || path == "/api" {
        return Err(missing.into());
    }
    let Some(root) = &app.config.web else {
        if path == "/favicon.svg" {
            return Ok(([(CONTENT_TYPE, "image/svg+xml")], FAVICON).into_response());
        }
        return Ok(Html(FALLBACK).into_response());
    };
    let relative = path.trim_start_matches('/');
    if relative.split('/').any(|p| p == "..") {
        return Err(missing.into());
    }
    let mut file = root.join(relative);
    if !fs::metadata(&file).await.is_ok_and(|m| m.is_file()) {
        file = root.join("index.html")
    }
    let file = fs::canonicalize(file).await.map_err(|_| missing)?;
    if !file.starts_with(root) {
        return Err(missing.into());
    }
    let mime = mime_guess::from_path(&file).first_or_octet_stream();
    let body = fs::read(&file).await.map_err(|_| missing)?;
    if file.extension().and_then(|e| e.to_str()) == Some("html") {
        return Ok((
            [
                (CONTENT_TYPE, mime.to_string()),
                (CACHE_CONTROL, "no-cache".into()),
            ],
            body,
        )
            .into_response());
    }
    Ok(([(CONTENT_TYPE, mime.to_string())], body).into_response())
}
