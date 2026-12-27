//! The interface for the browser, as files inside the program.

use axum::{
    http::{StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use rust_embed::Embed;

/// What `npm run build` makes in the folder `web`. It is empty if nobody did that before the program was built.
#[derive(Embed)]
#[folder = "../../web/dist"]
struct Files;

const START: &str = "index.html";

const MISSING: &str = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Miniaturist</title>
<style>:root { color-scheme: light dark; font: 17px/1.5 system-ui, sans-serif } body { max-width: 40rem; margin: 3rem auto }</style>
<h1>The interface is missing</h1>
<p>This program was built without its interface for the browser. Run <code>npm ci</code> and <code>npm run build</code> \
in the folder <code>web</code>, then build the program again. The command line and AI agents work without it.</p></html>";

/// The address of [`licences`] in the browser.
const LICENCES: &str = "licences.txt";

/// The licences of everything in the program, as one text.
pub fn licences() -> String {
    macro_rules! part {
        ($title:literal, $file:literal) => {
            ($title, include_str!(concat!("../../../", $file)).into())
        };
    }
    // Only builds with the interface have the first of these, and only released programs the second.
    let collected = |file| match Files::get(file) {
        Some(file) => String::from_utf8_lossy(&file.data).into_owned(),
        None => "They aren't in this build. scripts/release.sh collects them.".into(),
    };
    let parts: [(&str, String); 9] = [
        part!("Miniaturist", "LICENSE"),
        part!("Parts with a short note", "assets/licences.txt"),
        part!("DINOv3 License, for a part of the AI model", "assets/dinov3-licence.md"),
        part!("Typeface Bitter", "assets/fonts/bitter/OFL.txt"),
        part!("Typeface Pacifico", "assets/fonts/pacifico/OFL.txt"),
        part!("Typeface Quicksand", "assets/fonts/quicksand/OFL.txt"),
        part!("Typeface Rubik", "assets/fonts/rubik/OFL.txt"),
        ("Libraries of the page in the browser", collected("licenses/libraries.md")),
        ("Libraries of the program", collected("licenses/crates.txt")),
    ];
    let line = "=".repeat(70);
    let parts = parts.map(|(title, text)| format!("\n{line}\n{title}\n{line}\n\n{}\n", text.trim_end()));
    format!(
        "Miniaturist is free and open. It is built on the work of others. Built with DINOv3.\n{}",
        parts.concat()
    )
}

/// A file of the interface. Every other address outside of `/api` shows the page itself.
pub(crate) async fn page(address: Uri) -> Response {
    if address.path().starts_with("/api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let name = address.path().trim_start_matches('/');
    if name == LICENCES {
        return ([(header::CONTENT_TYPE, kind(name))], licences()).into_response();
    }
    let (name, file) = match Files::get(name) {
        Some(file) => (name, Some(file)),
        None => (START, Files::get(START)),
    };
    match file {
        Some(file) => ([(header::CONTENT_TYPE, kind(name))], file.data).into_response(),
        None => (StatusCode::NOT_FOUND, Html(MISSING)).into_response(),
    }
}

/// The type of a file, which a browser has to know before it uses the file.
fn kind(name: &str) -> &'static str {
    match name.rsplit_once('.').unwrap_or_default().1 {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "txt" | "md" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}
