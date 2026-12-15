//! Asks GitHub whether a newer Lectio has been released, and which file to
//! download for this computer. Lectio never updates itself: the UI shows a
//! notice with a Download button.

use serde::{Deserialize, Serialize};

const LATEST: &str = "https://api.github.com/repos/biswarupbiswas/lectio/releases/latest";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// The newer version, e.g. "0.1.2".
    pub version: String,
    /// The release page, with the release notes.
    pub page_url: String,
    /// The package for this computer, or the release page when unsure.
    pub download_url: String,
    /// What kind of file download_url is: "dmg", "deb", "rpm", "AppImage" or "page".
    pub kind: String,
    pub notes: String,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// "v0.1.10" -> [0, 1, 10]. Anything after a '-' or '+' is ignored.
fn parse_version(v: &str) -> Option<Vec<u64>> {
    let core = v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let parts: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty())
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// Which package suits this computer: the .dmg on macOS, the AppImage when
/// Lectio runs as one, otherwise .deb or .rpm by the system's package manager.
pub fn package_kind(os: &str, appimage: bool, has_dpkg: bool, has_rpm: bool) -> &'static str {
    match os {
        "macos" => "dmg",
        "linux" if appimage => "AppImage",
        "linux" if has_dpkg => "deb",
        "linux" if has_rpm => "rpm",
        "linux" => "AppImage",
        _ => "page",
    }
}

fn this_computer() -> &'static str {
    let exists = |p: &str| std::path::Path::new(p).exists();
    package_kind(
        std::env::consts::OS,
        std::env::var_os("APPIMAGE").is_some(),
        exists("/usr/bin/dpkg"),
        exists("/usr/bin/rpm"),
    )
}

/// The file the release workflow uploads under a fixed name for each kind.
fn fixed_name(kind: &str) -> Option<&'static str> {
    match kind {
        "dmg" => Some("Lectio_universal.dmg"),
        "deb" => Some("Lectio_amd64.deb"),
        "rpm" => Some("Lectio_x86_64.rpm"),
        "AppImage" => Some("Lectio_amd64.AppImage"),
        _ => None,
    }
}

/// The asset of this kind: the copy with a fixed name if there is one,
/// else any file with the right extension.
fn pick_asset<'a>(assets: &'a [Asset], kind: &str) -> Option<&'a Asset> {
    let fixed = fixed_name(kind)?;
    let ext = format!(".{kind}");
    assets.iter().find(|a| a.name == fixed).or_else(|| assets.iter().find(|a| a.name.ends_with(&ext)))
}

fn update_from(release: Release, current: &str, kind: &str) -> Option<UpdateInfo> {
    if release.draft || release.prerelease || !is_newer(&release.tag_name, current) {
        return None;
    }
    let asset = if kind == "page" { None } else { pick_asset(&release.assets, kind) };
    Some(UpdateInfo {
        version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        download_url: asset.map(|a| a.browser_download_url.clone()).unwrap_or_else(|| release.html_url.clone()),
        kind: if asset.is_some() { kind.to_string() } else { "page".into() },
        page_url: release.html_url,
        notes: release.body.unwrap_or_default(),
    })
}

/// The newer release, or None when this is the newest.
pub async fn check() -> Result<Option<UpdateInfo>, String> {
    let res = crate::sources::client()
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Couldn't reach GitHub to check for updates: {e}"))?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None); // no release published yet
    }
    if !res.status().is_success() {
        return Err(format!("GitHub answered {} when checking for updates.", res.status()));
    }
    let release: Release = res.json().await.map_err(|e| format!("Couldn't read GitHub's answer: {e}"))?;
    Ok(update_from(release, env!("CARGO_PKG_VERSION"), this_computer()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Asset {
        Asset { name: name.into(), browser_download_url: format!("https://example.org/{name}") }
    }

    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            html_url: "https://example.org/page".into(),
            body: Some("notes".into()),
            draft: false,
            prerelease: false,
            assets: vec![
                asset("Lectio_0.2.0_amd64.deb"),
                asset("Lectio_amd64.deb"),
                asset("Lectio-0.2.0-1.x86_64.rpm"),
                asset("Lectio_0.2.0_universal.dmg"),
                asset("Lectio_universal.app.tar.gz"),
            ],
        }
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
        assert!(is_newer("0.2.0-beta", "0.1.0"));
    }

    #[test]
    fn chooses_package_for_computer() {
        assert_eq!(package_kind("macos", false, false, false), "dmg");
        assert_eq!(package_kind("linux", true, true, false), "AppImage");
        assert_eq!(package_kind("linux", false, true, true), "deb");
        assert_eq!(package_kind("linux", false, false, true), "rpm");
        assert_eq!(package_kind("linux", false, false, false), "AppImage");
        assert_eq!(package_kind("windows", false, false, false), "page");
    }

    #[test]
    fn prefers_fixed_names_and_falls_back() {
        let u = update_from(release("v0.2.0"), "0.1.1", "deb").unwrap();
        assert_eq!((u.version.as_str(), u.kind.as_str()), ("0.2.0", "deb"));
        assert!(u.download_url.ends_with("/Lectio_amd64.deb"));
        // No fixed-name copy: the versioned file.
        let u = update_from(release("v0.2.0"), "0.1.1", "rpm").unwrap();
        assert!(u.download_url.ends_with("/Lectio-0.2.0-1.x86_64.rpm"));
        let u = update_from(release("v0.2.0"), "0.1.1", "dmg").unwrap();
        assert!(u.download_url.ends_with("_universal.dmg"));
        // Nothing for this kind: the release page.
        let u = update_from(release("v0.2.0"), "0.1.1", "AppImage").unwrap();
        assert_eq!((u.kind.as_str(), u.download_url.as_str()), ("page", "https://example.org/page"));
        // Same or older, or a draft: no update.
        assert!(update_from(release("v0.1.1"), "0.1.1", "deb").is_none());
        let mut draft = release("v0.3.0");
        draft.draft = true;
        assert!(update_from(draft, "0.1.1", "deb").is_none());
    }

    /// cargo test -- --ignored live_latest_release
    #[tokio::test]
    #[ignore]
    async fn live_latest_release() {
        let release: Release = crate::sources::client()
            .get(LATEST)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        for kind in ["dmg", "deb", "rpm", "AppImage"] {
            let u = update_from(Release { assets: release.assets.iter().map(|a| asset(&a.name)).collect(), body: release.body.clone(), html_url: release.html_url.clone(), tag_name: release.tag_name.clone(), draft: false, prerelease: false }, "0.0.1", kind).unwrap();
            println!("{kind}: {} -> {}", u.version, u.download_url);
            assert_eq!(u.download_url, format!("https://example.org/{}", fixed_name(kind).unwrap()));
        }
    }
}
