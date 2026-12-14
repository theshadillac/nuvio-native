//! **Combo fork (theshadillac): the owner's real Plex servers beside Nuvio.** When the app asks
//! "plex.tv" (this shim) for the account's servers, the answer is the shim itself plus the servers
//! the owner's real plex.tv account lists, so PlxNative's own multi-server discovery admits them
//! exactly as it would in upstream PlxNative: same resource records, same connection ranking,
//! same identity probe.
//!
//! Turned on by `<data>/shim/plex-token`, the Plex account token, readable only by this app.
//! Without that file nothing changes. The token is never logged; failures log their kind only.

use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TOKEN_FILE: &str = "plex-token";
const RESOURCES: &str = "https://plex.tv/api/v2/resources?includeHttps=1&includeRelay=1";
/// How long a server list is reused; discovery asks again on every boot and profile switch.
const FRESH: Duration = Duration::from_secs(300);

static CACHE: Mutex<Option<(Instant, Vec<Value>)>> = Mutex::new(None);

/// A plausible Plex token read from the file's text, or nothing.
pub fn token_from(text: &str) -> Option<String> {
    let token = text.trim();
    (!token.is_empty()
        && token.len() <= 256
        && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then(|| token.to_string())
}

/// The server records from a plex.tv `resources` answer, minus anything claiming to be this shim.
pub fn servers_from(answer: Value, shim_id: &str) -> Vec<Value> {
    let Value::Array(all) = answer else { return Vec::new() };
    all.into_iter()
        .filter(|r| r["provides"].as_str().is_some_and(|p| p.split(',').any(|x| x.trim() == "server")))
        .filter(|r| r["clientIdentifier"].as_str().is_some_and(|id| !id.is_empty() && id != shim_id))
        .filter(|r| r["accessToken"].as_str().is_some_and(|t| !t.is_empty()))
        .collect()
}

/// The owner's Plex account token from `<dir>/plex-token`, or nothing. Never logged.
pub fn token(dir: Option<&Path>) -> Option<String> {
    dir.and_then(|d| std::fs::read_to_string(d.join(TOKEN_FILE)).ok())
        .and_then(|text| token_from(&text))
}

/// The owner's real Plex servers, or none (no token file, or plex.tv unreachable with nothing
/// cached). `dir` is the shim's data directory.
pub fn servers(dir: Option<&Path>) -> Vec<Value> {
    let Some(token) = token(dir) else {
        return Vec::new();
    };
    {
        let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, list)) = cache.as_ref() {
            if at.elapsed() < FRESH {
                return list.clone();
            }
        }
    }
    let shim_id = crate::shim_core::MACHINE_ID;
    let headers = [
        "Accept: application/json".to_string(),
        format!("X-Plex-Token: {token}"),
        format!("X-Plex-Client-Identifier: {shim_id}-combo"),
        "X-Plex-Product: Plynuvio".to_string(),
    ];
    match plx_stremio::addon_http::request_json(RESOURCES, "GET", &headers, None, plx_stremio::addon_http::CONTROL) {
        Ok(answer) => {
            let list = servers_from(answer, shim_id);
            eprintln!("plynuvio: plex.tv lists {} server(s) beside Nuvio", list.len());
            *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), list.clone()));
            list
        }
        Err(error) => {
            let kind = match error {
                plx_stremio::model::Error::Status(code) => format!("HTTP {code}"),
                _ => "network or parse failure".to_string(),
            };
            eprintln!("plynuvio: plex.tv resources failed ({kind}); keeping the last list");
            CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, l)| l.clone()).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_plausible_token_turns_it_on() {
        assert_eq!(token_from("  abcDEF-123_x\n").as_deref(), Some("abcDEF-123_x"));
        assert_eq!(token_from(""), None);
        assert_eq!(token_from("has space"), None);
        assert_eq!(token_from(&"a".repeat(300)), None);
        assert_eq!(token_from("x;rm -rf /"), None);
    }

    #[test]
    fn only_real_servers_with_a_token_join_and_never_a_second_shim() {
        let answer = json!([
            {"name": "Office Mac", "provides": "server", "clientIdentifier": "abc", "accessToken": "t1",
             "connections": [{"protocol": "https", "uri": "https://10-0-0-5.x.plex.direct:32400", "local": true}]},
            {"name": "Phone", "provides": "client,player", "clientIdentifier": "p", "accessToken": "t2"},
            {"name": "Friend", "provides": "server", "clientIdentifier": "f", "accessToken": ""},
            {"name": "Loop", "provides": "server", "clientIdentifier": "shim", "accessToken": "t3"},
            {"name": "Both", "provides": "client, server", "clientIdentifier": "b", "accessToken": "t4"}
        ]);
        let names: Vec<_> = servers_from(answer, "shim").iter().map(|r| r["name"].as_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["Office Mac", "Both"]);
        assert!(servers_from(json!({"error": "x"}), "shim").is_empty());
    }

    #[test]
    fn no_token_file_means_no_extra_servers_and_no_network() {
        let dir = std::env::temp_dir().join(format!("combo-shim-plex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(servers(Some(&dir)).is_empty());
        assert!(servers(None).is_empty());
        std::fs::write(dir.join(TOKEN_FILE), "not a token!").unwrap();
        assert!(servers(Some(&dir)).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
