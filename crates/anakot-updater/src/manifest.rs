//! Release manifest & GitHub Releases API parsing + `SHA256SUMS.txt` extraction.

use crate::semver::{normalize_version, parse_semver};
use crate::types::{ReleaseInfo, UpdateError};
use serde_json::Value;

/// Validate a 64-character hexadecimal SHA-256 digest and return it lowercase.
pub fn validate_sha256_hex(raw: &str) -> Result<String, UpdateError> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(trimmed)
    } else {
        Err(UpdateError::MissingChecksum(format!(
            "invalid SHA-256 digest `{raw}` (expected 64 hex chars)"
        )))
    }
}

/// Returns `true` strictly when `url` parses as an `http://` or `https://` URL
/// without embedded userinfo whose exact host is loopback (`localhost`, `127.0.0.1`, or `[::1]`).
///
/// Rejects spoofed hosts such as `http://localhost.attacker.com/...`,
/// `http://127.0.0.1.attacker.com/...`, `http://localhost@attacker.com/...`,
/// and `http://[::1].attacker.com/...`.
pub fn is_loopback_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url.trim()) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    matches!(
        parsed.host_str().map(|h| h.to_ascii_lowercase()).as_deref(),
        Some("localhost" | "127.0.0.1" | "[::1]")
    )
}

/// Validate a download URL scheme (`https://` required for remote hosts;
/// `http://` permitted strictly for exact loopback hosts or explicit `allow_http`).
/// Rejects malformed URLs and URLs containing embedded userinfo (`user@host`).
pub fn validate_download_url(url: &str, allow_http: bool) -> Result<(), UpdateError> {
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).map_err(|err| {
        UpdateError::InvalidManifest(format!("invalid download URL `{trimmed}`: {err}"))
    })?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UpdateError::InvalidManifest(format!(
            "download URL `{trimmed}` must not contain embedded userinfo"
        )));
    }
    if parsed.host_str().is_none() {
        return Err(UpdateError::InvalidManifest(format!(
            "download URL `{trimmed}` is missing a host"
        )));
    }
    match parsed.scheme() {
        "https" => Ok(()),
        "http" if allow_http || is_loopback_url(trimmed) => Ok(()),
        _ => Err(UpdateError::InvalidManifest(format!(
            "unsupported or insecure download URL `{trimmed}` (HTTPS required)"
        ))),
    }
}

/// Parse standard `sha256sum` output (`<hash>  <filename>` or `<hash> *<filename>`)
/// and return the validated lowercase 64-hex SHA-256 digest for `asset_name`.
pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
    let wanted_basename = asset_name.rsplit('/').next().unwrap_or(asset_name).trim();
    if wanted_basename.is_empty() {
        return None;
    }

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(raw_name) = parts.next() else {
            continue;
        };
        let cleaned_name = raw_name.trim_start_matches('*');
        let line_basename = cleaned_name
            .rsplit('/')
            .next()
            .unwrap_or(cleaned_name)
            .trim();
        if line_basename == wanted_basename || cleaned_name == asset_name {
            if let Ok(valid) = validate_sha256_hex(hash) {
                return Some(valid);
            }
        }
    }
    None
}

/// Parsed release payload before optional secondary fetch of `SHA256SUMS.txt` or `latest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedReleasePayload {
    /// Complete release info (already includes validated `sha256`).
    Ready(ReleaseInfo),
    /// GitHub Releases API release that requires downloading `checksums_url`
    /// (and/or optional `latest_json_url`) to obtain the mandatory SHA-256 digest.
    NeedsChecksums {
        partial: ReleaseInfo,
        checksums_url: String,
        latest_json_url: Option<String>,
    },
}

fn first_str<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(val) = obj.get(*key).and_then(Value::as_str) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn first_u64(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<u64> {
    for key in keys {
        if let Some(val) = obj.get(*key).and_then(Value::as_u64) {
            return Some(val);
        }
    }
    None
}

fn infer_asset_name_from_url(url: &str) -> String {
    let clean = url.split(['?', '#']).next().unwrap_or(url);
    clean
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("anakot-linux-x86_64")
        .to_string()
}

/// Parse either a direct `latest.json` manifest OR a GitHub Releases API JSON response.
pub fn parse_release_payload(
    body: &str,
    allow_http: bool,
) -> Result<ParsedReleasePayload, UpdateError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|err| UpdateError::InvalidManifest(format!("invalid JSON: {err}")))?;
    let obj = value
        .as_object()
        .ok_or_else(|| UpdateError::InvalidManifest("expected JSON object".to_string()))?;

    // Branch 1: GitHub Releases API JSON (`assets` array + `tag_name`).
    if obj.get("assets").and_then(Value::as_array).is_some() && obj.contains_key("tag_name") {
        return parse_github_release(obj, allow_http);
    }

    // Branch 2: Direct `latest.json` manifest.
    let raw_version = first_str(obj, &["version", "tag", "tagName", "tag_name"])
        .ok_or_else(|| UpdateError::InvalidManifest("missing `version` field".to_string()))?;
    let parsed_ver = parse_semver(raw_version)?;
    let version = parsed_ver.to_string();
    let tag_name = first_str(obj, &["tag", "tagName", "tag_name"])
        .map(str::to_string)
        .unwrap_or_else(|| format!("v{version}"));

    let download_url = first_str(obj, &["url", "downloadUrl", "download_url"])
        .ok_or_else(|| UpdateError::InvalidManifest("missing `url` / `downloadUrl`".to_string()))?
        .to_string();
    validate_download_url(&download_url, allow_http)?;

    let raw_sha = first_str(obj, &["sha256", "sha256Hex", "checksum"]).ok_or_else(|| {
        UpdateError::MissingChecksum("manifest is missing required `sha256` field".to_string())
    })?;
    let sha256 = validate_sha256_hex(raw_sha)?;

    let asset_name = first_str(obj, &["assetName", "asset_name", "filename"])
        .map(str::to_string)
        .unwrap_or_else(|| infer_asset_name_from_url(&download_url));
    let notes = first_str(obj, &["notes", "body", "releaseNotes", "changelog"])
        .unwrap_or("")
        .to_string();
    let size_bytes = first_u64(obj, &["sizeBytes", "size_bytes", "size"]).unwrap_or(0);
    let published_at = first_str(obj, &["publishedAt", "published_at"]).map(str::to_string);

    Ok(ParsedReleasePayload::Ready(ReleaseInfo {
        version,
        tag_name,
        notes,
        asset_name,
        download_url,
        sha256,
        size_bytes,
        published_at,
    }))
}

fn parse_github_release(
    obj: &serde_json::Map<String, Value>,
    allow_http: bool,
) -> Result<ParsedReleasePayload, UpdateError> {
    let tag_name = first_str(obj, &["tag_name"])
        .ok_or_else(|| UpdateError::InvalidManifest("GitHub release missing `tag_name`".into()))?
        .to_string();
    let parsed_ver = parse_semver(&tag_name)?;
    let version = parsed_ver.to_string();
    let notes = obj
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let published_at = first_str(obj, &["published_at"]).map(str::to_string);

    let assets = obj
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| UpdateError::MissingAsset("GitHub release has no `assets` array".into()))?;

    struct GhAsset<'a> {
        name: &'a str,
        url: &'a str,
        size: u64,
        digest: Option<&'a str>,
    }

    let parsed_assets: Vec<GhAsset<'_>> = assets
        .iter()
        .filter_map(|item| {
            let map = item.as_object()?;
            let name = map.get("name")?.as_str()?.trim();
            let url = map.get("browser_download_url")?.as_str()?.trim();
            let size = map.get("size").and_then(Value::as_u64).unwrap_or(0);
            // GitHub REST API can expose `"digest": "sha256:<hex>"` on newer releases.
            let digest = map.get("digest").and_then(Value::as_str).map(str::trim);
            if name.is_empty() || url.is_empty() {
                None
            } else {
                Some(GhAsset {
                    name,
                    url,
                    size,
                    digest,
                })
            }
        })
        .collect();

    // Prefer standalone raw Linux x86_64 binary, then `.tar.gz` Linux x86_64 tarball.
    let chosen = parsed_assets
        .iter()
        .find(|a| a.name == "anakot-linux-x86_64")
        .or_else(|| {
            parsed_assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.contains("linux")
                    && (lower.contains("x86_64") || lower.contains("amd64"))
                    && lower.ends_with(".tar.gz")
            })
        })
        .or_else(|| {
            parsed_assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.starts_with("anakot")
                    && lower.contains("linux")
                    && !lower.ends_with(".txt")
                    && !lower.ends_with(".json")
                    && !lower.ends_with(".sha256")
            })
        })
        .ok_or_else(|| {
            UpdateError::MissingAsset(format!(
                "release `{tag_name}` contains no Linux x86_64 asset"
            ))
        })?;

    validate_download_url(chosen.url, allow_http)?;

    // Check if GitHub API directly provided a `sha256:<hex>` digest on the asset.
    if let Some(raw_digest) = chosen.digest {
        let hex_part = raw_digest
            .strip_prefix("sha256:")
            .or_else(|| raw_digest.strip_prefix("SHA256:"))
            .unwrap_or(raw_digest);
        if let Ok(sha256) = validate_sha256_hex(hex_part) {
            return Ok(ParsedReleasePayload::Ready(ReleaseInfo {
                version,
                tag_name,
                notes,
                asset_name: chosen.name.to_string(),
                download_url: chosen.url.to_string(),
                sha256,
                size_bytes: chosen.size,
                published_at,
            }));
        }
    }

    let checksums_url = parsed_assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower == "sha256sums.txt"
                || lower == "sha256sums"
                || lower == format!("{}.sha256", chosen.name.to_ascii_lowercase())
        })
        .map(|a| a.url.to_string());

    let latest_json_url = parsed_assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("latest.json"))
        .map(|a| a.url.to_string());

    let Some(checksums_url) = checksums_url.or_else(|| latest_json_url.clone()) else {
        return Err(UpdateError::MissingChecksum(format!(
            "release `{tag_name}` has no SHA256SUMS.txt or latest.json asset"
        )));
    };
    validate_download_url(&checksums_url, allow_http)?;
    if let Some(ref lj) = latest_json_url {
        validate_download_url(lj, allow_http)?;
    }

    Ok(ParsedReleasePayload::NeedsChecksums {
        partial: ReleaseInfo {
            version: normalize_version(&version),
            tag_name,
            notes,
            asset_name: chosen.name.to_string(),
            download_url: chosen.url.to_string(),
            sha256: String::new(),
            size_bytes: chosen.size,
            published_at,
        },
        checksums_url,
        latest_json_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn parses_direct_latest_json_manifest() {
        let json = format!(
            r#"{{
                "version": "v0.2.0",
                "tag": "v0.2.0",
                "notes": "Faster GPU waveforms",
                "assetName": "anakot-linux-x86_64",
                "url": "https://github.com/jackyjky123-ship-it/anakot/releases/download/v0.2.0/anakot-linux-x86_64",
                "sha256": "{SAMPLE_SHA}",
                "sizeBytes": 22100000
            }}"#
        );
        match parse_release_payload(&json, false).unwrap() {
            ParsedReleasePayload::Ready(info) => {
                assert_eq!(info.version, "0.2.0");
                assert_eq!(info.tag_name, "v0.2.0");
                assert_eq!(info.asset_name, "anakot-linux-x86_64");
                assert_eq!(info.sha256, SAMPLE_SHA);
                assert_eq!(info.size_bytes, 22_100_000);
            }
            other => panic!("expected Ready, got {other:?}"),
        }
    }

    #[test]
    fn parses_github_release_and_sha256sums() {
        let gh = r#"{
            "tag_name": "v0.3.0",
            "body": "Native updater support",
            "published_at": "2026-12-27T14:00:00Z",
            "assets": [
                {
                    "name": "anakot-v0.3.0-linux-x86_64.tar.gz",
                    "size": 10240000,
                    "browser_download_url": "https://github.com/jackyjky123-ship-it/anakot/releases/download/v0.3.0/anakot-v0.3.0-linux-x86_64.tar.gz"
                },
                {
                    "name": "anakot-linux-x86_64",
                    "size": 22000000,
                    "browser_download_url": "https://github.com/jackyjky123-ship-it/anakot/releases/download/v0.3.0/anakot-linux-x86_64"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "size": 200,
                    "browser_download_url": "https://github.com/jackyjky123-ship-it/anakot/releases/download/v0.3.0/SHA256SUMS.txt"
                }
            ]
        }"#;

        match parse_release_payload(gh, false).unwrap() {
            ParsedReleasePayload::NeedsChecksums {
                partial,
                checksums_url,
                ..
            } => {
                assert_eq!(partial.version, "0.3.0");
                assert_eq!(partial.asset_name, "anakot-linux-x86_64");
                assert!(checksums_url.ends_with("SHA256SUMS.txt"));
            }
            other => panic!("expected NeedsChecksums, got {other:?}"),
        }

        let sums = format!(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  anakot-v0.3.0-linux-x86_64.tar.gz\n\
             {SAMPLE_SHA}  dist/anakot-linux-x86_64\n"
        );
        assert_eq!(
            parse_sha256sums(&sums, "anakot-linux-x86_64").as_deref(),
            Some(SAMPLE_SHA)
        );
    }

    #[test]
    fn rejects_manifest_without_sha256() {
        let json = r#"{
            "version": "0.2.0",
            "url": "https://example.com/anakot-linux-x86_64"
        }"#;
        assert!(matches!(
            parse_release_payload(json, false),
            Err(UpdateError::MissingChecksum(_))
        ));
    }

    #[test]
    fn rejects_spoofed_loopback_and_userinfo_urls() {
        let spoofed = [
            "http://localhost.attacker.com/anakot-linux-x86_64",
            "http://127.0.0.1.attacker.com/anakot-linux-x86_64",
            "http://localhost@attacker.com/anakot-linux-x86_64",
            "http://[::1].attacker.com/anakot-linux-x86_64",
            "http://127.0.0.1:80@attacker.com/anakot-linux-x86_64",
            "https://localhost@attacker.com/anakot-linux-x86_64",
            "http://example.com/anakot-linux-x86_64",
            "file:///etc/passwd",
        ];
        for url in spoofed {
            assert!(
                !is_loopback_url(url),
                "spoofed URL `{url}` must not be treated as loopback"
            );
            assert!(
                matches!(
                    validate_download_url(url, false),
                    Err(UpdateError::InvalidManifest(_))
                ),
                "spoofed/insecure URL `{url}` must be rejected"
            );
        }

        let valid_loopback = [
            "http://localhost/latest.json",
            "http://localhost:8080/anakot-linux-x86_64",
            "http://127.0.0.1:4242/anakot-linux-x86_64",
            "http://[::1]:4242/anakot-linux-x86_64",
            "https://localhost:8443/latest.json",
        ];
        for url in valid_loopback {
            assert!(is_loopback_url(url), "expected loopback for `{url}`");
            assert!(
                validate_download_url(url, false).is_ok(),
                "expected valid loopback URL `{url}`"
            );
        }

        assert!(validate_download_url(
            "https://github.com/jackyjky123-ship-it/anakot/releases/download/v0.1.0/anakot-linux-x86_64",
            false
        )
        .is_ok());
    }
}
