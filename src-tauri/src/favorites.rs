//! Favorites as a file: a small JSON document that Settings exports and imports.
//!
//! The dialogs run here, so the webview gets no access to files. Inside Flatpak they go through the
//! desktop's file chooser portal, which opens just the picked file to the sandbox.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{Runtime, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use crate::error::{AppError, AppResult};
use crate::radio_browser::models::Station;

/// Marks the file as ours, so another JSON file isn't taken for an empty list.
const FORMAT: &str = "airglow-fm-favorites";
/// Raise it only when older versions could no longer read the file.
const VERSION: u32 = 1;
/// A station takes about 1 KB, so this only stops files that can't be ours.
const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// Dialog text in the UI language.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDialogText {
    title: String,
    /// Name of the file type in the dialog's filter.
    file_type: String,
}

#[derive(Serialize)]
struct FavoritesFile<'a> {
    format: &'a str,
    version: u32,
    stations: &'a [Station],
}

/// Read before the stations, which a newer version may store differently.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

#[derive(Deserialize)]
struct Body {
    stations: Vec<Station>,
}

pub async fn export<R: Runtime>(
    window: WebviewWindow<R>,
    stations: Vec<Station>,
    file_name: String,
    text: FileDialogText,
) -> AppResult<bool> {
    blocking(move || {
        let Some(path) = dialog(&window, text).set_file_name(file_name).blocking_save_file() else {
            return Ok(false);
        };
        write(&local_path(path).map_err(save_error)?, &stations)?;
        Ok(true)
    })
    .await
}

pub async fn import<R: Runtime>(window: WebviewWindow<R>, text: FileDialogText) -> AppResult<Option<Vec<Station>>> {
    blocking(move || {
        let Some(path) = dialog(&window, text).blocking_pick_file() else {
            return Ok(None);
        };
        read(&local_path(path).map_err(read_error)?).map(Some)
    })
    .await
}

fn dialog<R: Runtime>(window: &WebviewWindow<R>, text: FileDialogText) -> FileDialogBuilder<R> {
    let dialog = window.dialog().file().set_title(text.title).add_filter(text.file_type, &["json"]);
    // As the plugin's own JS API does: on Linux it sets no parent.
    #[cfg(any(windows, target_os = "macos"))]
    let dialog = dialog.set_parent(window);
    dialog
}

/// The dialog stays open as long as the user likes, so it must not hold an async worker.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| AppError::Favorites(e.to_string()))?
}

fn local_path(path: FilePath) -> Result<std::path::PathBuf, String> {
    path.into_path().map_err(|e| e.to_string())
}

fn save_error(e: impl ToString) -> AppError {
    AppError::Favorites(format!("Can't save the favorites file: {}", e.to_string()))
}

fn read_error(e: impl ToString) -> AppError {
    AppError::Favorites(format!("Can't read the favorites file: {}", e.to_string()))
}

fn write(path: &Path, stations: &[Station]) -> AppResult<()> {
    let file = FavoritesFile { format: FORMAT, version: VERSION, stations };
    let mut json = serde_json::to_vec_pretty(&file).map_err(save_error)?;
    json.push(b'\n');
    // Not through a temporary file and a rename: the portal grants the picked file only.
    std::fs::write(path, json).map_err(save_error)
}

fn read(path: &Path) -> AppResult<Vec<Station>> {
    let mut json = Vec::new();
    let file = std::fs::File::open(path).map_err(read_error)?;
    file.take(MAX_BYTES + 1).read_to_end(&mut json).map_err(read_error)?;
    if json.len() as u64 > MAX_BYTES {
        return Err(not_favorites());
    }
    parse(&json)
}

fn not_favorites() -> AppError {
    AppError::Favorites("This is not an Airglow FM favorites file".into())
}

fn parse(json: &[u8]) -> AppResult<Vec<Station>> {
    // Some editors on Windows put a byte order mark in front.
    let json = json.strip_prefix(b"\xef\xbb\xbf").unwrap_or(json);
    let header: Header = serde_json::from_slice(json).map_err(|_| not_favorites())?;
    if header.format != FORMAT {
        return Err(not_favorites());
    }
    if header.version > VERSION {
        return Err(AppError::Favorites("This favorites file is from a newer version of Airglow FM".into()));
    }
    let body: Body = serde_json::from_slice(json).map_err(|_| not_favorites())?;
    Ok(body.stations.into_iter().filter_map(checked).collect())
}

/// The file may come from someone else, and the app opens these links and puts the id into API
/// paths. Drops a station that can't be played and blanks optional links that aren't http(s).
fn checked(mut station: Station) -> Option<Station> {
    let id = &station.stationuuid;
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    for link in [&mut station.url, &mut station.url_resolved, &mut station.homepage, &mut station.favicon] {
        if !is_web_link(link) {
            link.clear();
        }
    }
    (!station.url.is_empty() || !station.url_resolved.is_empty()).then_some(station)
}

fn is_web_link(link: &str) -> bool {
    reqwest::Url::parse(link).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(id: &str, url: &str) -> Station {
        serde_json::from_value(serde_json::json!({
            "stationuuid": id, "name": "Radio Čačak", "url": url, "homepage": "https://example.com/",
            "tags": "jazz,world", "votes": 12, "bitrate": 128,
        }))
        .unwrap()
    }

    fn file(format: &str, version: u32, stations: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({ "format": format, "version": version, "stations": stations })).unwrap()
    }

    #[test]
    fn exported_file_reads_back_in_order() {
        let path = std::env::temp_dir().join(format!("airglow-favorites-{}.json", std::process::id()));
        let stations = [station("b-2", "http://example.com/b"), station("a-1", "https://example.com/a")];
        write(&path, &stations).unwrap();
        let read = read(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(serde_json::to_value(read.unwrap()).unwrap(), serde_json::to_value(stations).unwrap());
    }

    #[test]
    fn rejects_other_files() {
        for json in [&b"not json"[..], b"[]", b"{}", &file("something-else", 1, serde_json::json!([]))] {
            assert_eq!(parse(json).unwrap_err().to_string(), "This is not an Airglow FM favorites file");
        }
        // A newer file is recognised even if its stations look different.
        let newer = parse(&file(FORMAT, VERSION + 1, serde_json::json!({ "groups": [] }))).unwrap_err();
        assert_eq!(newer.to_string(), "This favorites file is from a newer version of Airglow FM");
    }

    #[test]
    fn drops_what_is_unsafe_to_use() {
        let mut odd_links = station("ok-1", "http://example.com/live");
        odd_links.homepage = "file:///etc/passwd".into();
        odd_links.favicon = "javascript:alert(1)".into();
        let stations = serde_json::json!([
            odd_links,
            station("../vote/x", "http://example.com/live"),
            station("", "http://example.com/live"),
            station("no-stream", "file:///etc/passwd"),
        ]);
        let mut json = b"\xef\xbb\xbf".to_vec();
        json.extend(file(FORMAT, VERSION, stations));
        let read = parse(&json).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].stationuuid, "ok-1");
        assert_eq!((read[0].homepage.as_str(), read[0].favicon.as_str()), ("", ""));
        assert_eq!(read[0].url, "http://example.com/live");
    }

    #[test]
    fn keeps_stations_added_by_url() {
        let custom = station("custom-0123456789abcdef0123456789abcdef", "http://example.com:8000/live");
        let read = parse(&file(FORMAT, VERSION, serde_json::json!([custom]))).unwrap();
        assert_eq!(read[0].stationuuid, custom.stationuuid);
        assert_eq!(read[0].url, custom.url);
    }

    #[test]
    fn missing_file_is_a_plain_sentence() {
        let error = read(Path::new("/no/such/favorites.json")).unwrap_err().to_string();
        assert!(error.starts_with("Can't read the favorites file: "), "{error}");
    }
}
