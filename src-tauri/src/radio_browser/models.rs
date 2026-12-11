//! Radio Browser API types. Field names follow the API (https://api.radio-browser.info/)
//! and are passed through to the UI unchanged; see `src/lib/types.ts`.

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Station {
    pub stationuuid: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub url_resolved: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub favicon: String,
    /// Comma-separated in the API.
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub countrycode: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub languagecodes: String,
    #[serde(default, deserialize_with = "lenient_i64")]
    pub votes: i64,
    #[serde(default)]
    pub codec: String,
    #[serde(default, deserialize_with = "lenient_i64")]
    pub bitrate: i64,
    #[serde(default, deserialize_with = "lenient_i64")]
    pub hls: i64,
    #[serde(default, deserialize_with = "lenient_i64")]
    pub lastcheckok: i64,
    #[serde(default, deserialize_with = "lenient_string")]
    pub lastchecktime_iso8601: String,
    #[serde(default, deserialize_with = "lenient_i64")]
    pub clickcount: i64,
    #[serde(default, deserialize_with = "lenient_i64")]
    pub clicktrend: i64,
}

/// Tag, country or language with its station count.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    /// Only countries have one (`iso_3166_1`), mapped here.
    #[serde(default, alias = "iso_3166_1", skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iso_639: Option<String>,
    #[serde(default, deserialize_with = "lenient_i64")]
    pub stationcount: i64,
}

/// Response of `/json/url/{uuid}` (the click endpoint).
#[derive(Clone, Debug, Deserialize)]
pub struct ClickResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub url: String,
}

/// Response of `/json/vote/{uuid}`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoteResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ServerEntry {
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortOrder {
    #[default]
    Popular,
    Trending,
    TopVoted,
    Name,
    Random,
}

impl SortOrder {
    /// (API `order` value, `reverse`)
    pub fn api_params(self) -> (&'static str, bool) {
        match self {
            Self::Popular => ("clickcount", true),
            Self::Trending => ("clicktrend", true),
            Self::TopVoted => ("votes", true),
            Self::Name => ("name", false),
            Self::Random => ("random", false),
        }
    }
}

/// Search and filter options from the Browse and Filters screens.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchQuery {
    pub name: Option<String>,
    pub tag: Option<String>,
    pub countrycode: Option<String>,
    pub language: Option<String>,
    pub order: SortOrder,
    pub codec: Option<String>,
    pub bitrate_min: Option<u32>,
    /// Defaults to true in the UI.
    pub hide_broken: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

// The API is mostly consistent, but some mirrors have returned numbers as strings or null.
fn lenient_i64<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum V {
        I(i64),
        F(f64),
        S(String),
        B(bool),
        N(()),
    }
    Ok(match Option::<V>::deserialize(d)? {
        Some(V::I(i)) => i,
        Some(V::F(f)) => f as i64,
        Some(V::S(s)) => s.trim().parse().unwrap_or(0),
        Some(V::B(b)) => b as i64,
        Some(V::N(())) | None => 0,
    })
}

fn lenient_string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_api_station() {
        let json = r#"{"changeuuid":"x","stationuuid":"9617a958-0601-11e8-ae97-52543be04c81",
            "name":"FIP","url":"http://direct.fipradio.fr/live/fip-midfi.mp3",
            "url_resolved":"http://icecast.radiofrance.fr/fip-midfi.mp3","homepage":"https://www.fip.fr/",
            "favicon":"","tags":"jazz,world","country":"France","countrycode":"FR","state":"Paris",
            "language":"french","languagecodes":"fr","votes":"12","lastchangetime_iso8601":null,
            "codec":"MP3","bitrate":128,"hls":0,"lastcheckok":1,"lastchecktime_iso8601":null,
            "clickcount":1234,"clicktrend":-3,"has_extended_info":false}"#;
        let s: Station = serde_json::from_str(json).unwrap();
        assert_eq!(s.name, "FIP");
        assert_eq!(s.votes, 12);
        assert_eq!(s.clicktrend, -3);
        assert_eq!(s.lastchecktime_iso8601, "");
    }

    #[test]
    fn parses_country_category() {
        let c: Category = serde_json::from_str(r#"{"name":"France","iso_3166_1":"FR","stationcount":900}"#).unwrap();
        assert_eq!(c.code.as_deref(), Some("FR"));
    }
}
