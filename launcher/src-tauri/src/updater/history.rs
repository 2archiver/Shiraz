//! Release selection is repeated at install time. The UI supplies a tag, never URLs.
use super::*;
use serde::de::DeserializeOwned;

// v0.4.15 introduced the shared launcher/core build stamp.
// Shiraz: its first release, 0.1.0, already carries the stamp.
const FIRST_PAIRED_BUILD: &str = "0.1.0";

fn stable(tag: &str) -> Option<SemVer> {
    let version = parse_semver(tag)?;
    // Shiraz 3.1: a two-part tag (`v3.1`) is the same release as `v3.1.0`.
    let three = tag == format!("v{}.{}.{}", version.major, version.minor, version.patch);
    let two = version.patch == 0 && tag == format!("v{}.{}", version.major, version.minor);
    (three || two).then_some(version)
}

fn rollback_version(tag: &str) -> Result<SemVer> {
    rollback_version_for(tag, CURRENT_VERSION)
}

/// [`rollback_version`] for a launcher of version `current` (tests try later launchers).
fn rollback_version_for(tag: &str, current: &str) -> Result<SemVer> {
    let version = stable(tag).context("Choose a stable release tag such as v0.1.0")?;
    ensure!(
        version >= parse_semver(FIRST_PAIRED_BUILD).unwrap()
            && version < parse_semver(current).context("Invalid launcher version")?,
        "Choose an older Shiraz release from v{FIRST_PAIRED_BUILD} onward"
    );
    Ok(version)
}

pub(super) fn response_text(response: reqwest::blocking::Response, limit: u64) -> Result<String> {
    ensure!(
        allowed_update_url(response.url().as_str()),
        "Unexpected release host"
    );
    let mut text = String::new();
    response.take(limit + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= limit,
        "Release response exceeds size limit"
    );
    Ok(text)
}

fn fetch<T: DeserializeOwned>(source: Source, suffix: &str) -> Result<T> {
    let client = http_client(Duration::from_secs(20))?;
    let mut request = client.get(format!("{}{suffix}", source.api()));
    if source == Source::GitHub {
        request = request
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
    } else {
        request = request.header("Accept", "application/json");
    }
    let name = source.name();
    let response = request
        .send()
        .with_context(|| format!("Checking {name} for releases"))?;
    ensure!(
        response.status().is_success(),
        "{name} returned HTTP {}",
        response.status()
    );
    serde_json::from_str(&response_text(response, 8 * 1024 * 1024)?)
        .with_context(|| format!("Parsing {name} release metadata"))
}

fn info(source: Source, release: GitHubRelease, requested: Option<&str>) -> Result<UpdateInfo> {
    let tag = release.tag_name.as_str();
    ensure!(
        !release.draft && !release.prerelease && stable(tag).is_some(),
        "Expected a stable release"
    );
    if let Some(expected) = requested {
        ensure!(
            tag == expected,
            "Requested {expected}, but {} returned {tag}",
            source.name()
        );
    }
    let page = source.page();
    let release_url = format!("{page}/tag/{tag}");
    ensure!(release.html_url == release_url, "Unexpected release page");
    let asset = |name: &str| -> Result<&GitHubAsset> {
        let mut matches = release
            .assets
            .iter()
            .filter(|a| a.name.eq_ignore_ascii_case(name));
        let file = matches
            .next()
            .with_context(|| format!("{tag} is missing {name}"))?;
        ensure!(
            matches.next().is_none() && file.name == name,
            "Ambiguous release asset {name}"
        );
        ensure!(
            file.browser_download_url == format!("{page}/download/{tag}/{name}"),
            "Unexpected {name} URL for {tag}"
        );
        Ok(file)
    };
    let zip = asset(ASSET_NAME)?;
    let sums = asset(CHECKSUMS_NAME)?;
    ensure!(
        (1..=MAX_RELEASE_ZIP).contains(&zip.size) && (1..=65536).contains(&sums.size),
        "Invalid release asset size"
    );
    // Shiraz 1.6.1: the small zip without the FSR, XeSS and DittoSR runtimes.
    // Older releases have none; the updater then takes the full zip.
    let update = release
        .assets
        .iter()
        .any(|a| a.name.eq_ignore_ascii_case(UPDATE_ASSET_NAME))
        .then(|| asset(UPDATE_ASSET_NAME))
        .transpose()?;
    if let Some(update) = update {
        ensure!((1..=MAX_RELEASE_ZIP).contains(&update.size), "Invalid release asset size");
    }
    let latest_version = tag[1..].to_owned();
    Ok(UpdateInfo {
        current_version: super::shown_version(CURRENT_VERSION),
        update_available: is_newer(CURRENT_VERSION, &latest_version),
        // The tag's own version: the launcher installs a picked older
        // release by `v` + this, so it stays as the tag has it (`v2.9.0`, `v3.1`).
        latest_version,
        release_name: release
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| tag.to_owned()),
        release_url,
        notes: release.body.unwrap_or_default(),
        asset_url: Some(zip.browser_download_url.clone()),
        asset_size: Some(zip.size),
        update_url: update.map(|u| u.browser_download_url.clone()),
        update_size: update.map(|u| u.size),
        checksums_url: Some(sums.browser_download_url.clone()),
        source: source.name().to_owned(),
    })
}

pub(super) fn release(source: Source, tag: Option<&str>) -> Result<UpdateInfo> {
    let suffix = match tag {
        Some(tag) => {
            ensure!(stable(tag).is_some(), "Invalid release tag");
            format!("/tags/{tag}")
        }
        None => "/latest".to_owned(),
    };
    info(source, fetch(source, &suffix)?, tag)
}

pub(super) fn rollback(tag: &str) -> Result<UpdateInfo> {
    rollback_version(tag)?;
    // Shiraz: GitHub only (VODKA's mirror holds VODKA's releases).
    release(Source::GitHub, Some(tag)).map_err(|github| anyhow!("Could not verify {tag}. GitHub: {github:#}"))
}

fn eligible(source: Source, releases: Vec<GitHubRelease>) -> Vec<UpdateInfo> {
    eligible_for(source, releases, CURRENT_VERSION)
}

fn eligible_for(source: Source, releases: Vec<GitHubRelease>, current: &str) -> Vec<UpdateInfo> {
    let mut versions = std::collections::BTreeMap::new();
    for release in releases {
        if let Ok(version) = rollback_version_for(&release.tag_name, current)
            && let Ok(info) = info(source, release, None)
        {
            versions.entry(version).or_insert(info);
        }
    }
    versions.into_values().rev().collect()
}

fn list(source: Source) -> Result<Vec<UpdateInfo>> {
    let suffix = match source {
        Source::GitHub => "?per_page=100",
    };
    Ok(eligible(source, fetch(source, suffix)?))
}

pub fn previous_releases() -> Result<Vec<UpdateInfo>> {
    // Shiraz: GitHub only (VODKA's mirror holds VODKA's releases).
    list(Source::GitHub).map_err(|github| anyhow!("Could not list releases. GitHub: {github:#}"))
}

// The checksum authenticates the ZIP against the release metadata. Check the
// actual payload as well to catch mislabelled or mixed release artifacts.
fn build_stamp(exe: &[u8]) -> Result<&[u8]> {
    ensure!(exe.starts_with(b"MZ"), "Not a Shiraz executable");
    let mut stamp = None;
    for (offset, _) in exe.iter().enumerate().filter(|(_, b)| **b == b'V') {
        let Some(id) = exe[offset..]
            .strip_prefix(b"VODKA-BUILD-ID:")
            .and_then(|tail| tail.get(..28))
        else {
            continue;
        };
        if id[..12].iter().all(u8::is_ascii_hexdigit)
            && id[12] == b'-'
            && id[13..27].iter().all(u8::is_ascii_digit)
            && id[27] == b';'
        {
            ensure!(
                stamp.is_none_or(|prev| prev == id),
                "Conflicting Shiraz build IDs"
            );
            stamp = Some(id);
        }
    }
    stamp.context("Missing Shiraz build ID")
}

// A suffix alone does not prove this is a self-update artifact. The runner
// also carries a build ID, so require the launcher's config filename as well.
pub(super) fn launcher_backup(bytes: &[u8]) -> bool {
    const CONFIG: &[u8] = b"launcher-config.json";
    build_stamp(bytes).is_ok() && bytes.windows(CONFIG.len()).any(|word| word == CONFIG)
}

pub(super) fn verify_pair(tag: &str, core: &[u8], launcher: &[u8]) -> Result<()> {
    let version = rollback_version(tag)?;
    ensure!(
        build_stamp(core)? == build_stamp(launcher)?,
        "Launcher and runner builds do not match"
    );
    // Tauri writes both file and product versions in VS_FIXEDFILEINFO.
    // Include its resource key and padding to avoid matching a stray DWORD.
    let ms =
        u32::from(u16::try_from(version.major)?) << 16 | u32::from(u16::try_from(version.minor)?);
    let ls = u32::from(u16::try_from(version.patch)?) << 16;
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, ms, ls, ms, ls]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let key = b"V\0S\0_\0V\0E\0R\0S\0I\0O\0N\0_\0I\0N\0F\0O\0\0\0\0\0";
    ensure!(
        launcher.iter().enumerate().any(|(i, byte)| *byte == 0xbd
            && launcher[..i].ends_with(key)
            && launcher[i..].starts_with(&fixed)),
        "Downloaded launcher does not report version {tag}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shiraz 3.0.0's own rule, as it shipped (`updater/history.rs` at v3.0.0): a
    /// release counts only when its tag is `vMAJOR.MINOR.PATCH`. Installed 3.0.0
    /// launchers read only the latest release, so every 3.x tag must pass it.
    fn stable_in_3_0_0(tag: &str) -> bool {
        parse_semver(tag).is_some_and(|v| tag == format!("v{}.{}.{}", v.major, v.minor, v.patch))
    }

    /// The tag release.yml asks for: three parts before 3.5, the version as shown from 3.5 on.
    fn release_tag(version: &str) -> String {
        let v = parse_semver(version).unwrap();
        if (v.major, v.minor) < (3, 5) { format!("v{version}") } else { format!("v{}", super::shown_version(version)) }
    }

    #[test]
    fn this_releases_tag_is_the_one_release_yml_asks_for_and_launchers_from_3_1_take_it() {
        let tag = release_tag(CURRENT_VERSION);
        assert!(stable(&tag).is_some(), "{tag}");
        let version = parse_semver(CURRENT_VERSION).unwrap();
        if (version.major, version.minor) < (3, 5) {
            // Up to 3.4 a 3.0.0 launcher still finds it.
            assert!(stable_in_3_0_0(&tag), "{tag}");
        }
        assert_eq!(release_tag("3.4.0"), "v3.4.0");
        assert_eq!(release_tag("3.5.0"), "v3.5");
        assert_eq!(release_tag("3.5.1"), "v3.5.1");
        assert_eq!(release_tag("4.0.0"), "v4.0");
        // A 3.0.0 launcher refuses a two-part tag; it sees v3.4.0 as newer.
        assert!(!stable_in_3_0_0("v3.5") && stable_in_3_0_0("v3.4.0") && is_newer("3.0.0", "v3.4.0"));
        let release = include_str!("../../../../.github/workflows/release.yml");
        assert!(
            release.contains("$twoPart = ([int]$parts[0] -gt 3) -or ([int]$parts[0] -eq 3 -and [int]$parts[1] -ge 5)"),
            "release.yml no longer switches to two-part tags at 3.5"
        );
        assert!(release.contains("if ($env:TAG -ne \"v$version\")"));
        assert!(release.contains("} elseif ($env:TAG -ne \"v$shown\") {"));
    }

    /// The whole path with v3.5 as the latest release, for this launcher and for 3.1, 3.2 and
    /// 3.3 launchers, whose `stable`, `info` and `eligible` are this file's (3.3 dropped only
    /// VODKA's mirror, which was never asked).
    #[test]
    fn a_two_part_v3_5_release_is_found_listed_installed_and_rolled_back_from() {
        let page = Source::GitHub.page();
        let latest = || {
            let mut release = fixture(Source::GitHub, "v3.5");
            release.assets.push(GitHubAsset {
                name: UPDATE_ASSET_NAME.into(),
                size: 42,
                browser_download_url: format!("{page}/download/v3.5/{UPDATE_ASSET_NAME}"),
            });
            release.name = Some("Shiraz 3.5".into());
            release
        };
        // Found as the latest (`/latest`) and by its tag (`/tags/v3.5`, a rollback).
        let found = info(Source::GitHub, latest(), None).unwrap();
        assert!(info(Source::GitHub, latest(), Some("v3.5")).is_ok());
        assert!(info(Source::GitHub, latest(), Some("v3.5.0")).is_err(), "the tag must be the one asked for");
        assert_eq!(found.latest_version, "3.5");
        assert_eq!(found.release_name, "Shiraz 3.5");
        assert_eq!(found.release_url, format!("{page}/tag/v3.5"));
        let link = |name: &str| Some(format!("{page}/download/v3.5/{name}"));
        assert_eq!(found.asset_url, link(ASSET_NAME));
        assert_eq!(found.update_url, link(UPDATE_ASSET_NAME), "the small update zip");
        assert_eq!(found.checksums_url, link(CHECKSUMS_NAME));
        for older in ["3.1.0", "3.2.0", "3.3.0", "3.4.0"] {
            assert!(is_newer(older, &found.latest_version), "{older}");
        }
        assert!(!is_newer("3.5.0", "3.5") && !is_newer("3.5.0", "v3.5"));
        // Previous versions, a mix of three- and two-part tags, newest first; the launcher
        // installs a pick as `v` + latest_version, which is the tag itself.
        let mix = || -> Vec<GitHubRelease> {
            ["v3.3.0", "v3.4.0", "v3.5", "v3.6"].map(|tag| fixture(Source::GitHub, tag)).into()
        };
        let listed = |current: &str| -> Vec<String> {
            eligible_for(Source::GitHub, mix(), current).into_iter().map(|i| i.latest_version).collect()
        };
        assert_eq!(listed("3.6.0"), ["3.5", "3.4.0", "3.3.0"]);
        assert_eq!(listed("3.5.0"), ["3.4.0", "3.3.0"]);
        assert_eq!(listed("3.4.0"), ["3.3.0"]);
        for (current, tag) in [("3.6.0", "v3.5"), ("3.5.0", "v3.4.0"), ("3.5.1", "v3.5")] {
            let v = rollback_version_for(tag, current).unwrap();
            assert_eq!((v.major, v.minor, v.patch), (3, tag[3..4].parse().unwrap(), 0), "{tag}");
        }
        // Not offered: the launcher's own version or a newer one.
        assert!(rollback_version_for("v3.5", "3.5.0").is_err());
        assert!(rollback_version_for("v3.5", "3.4.0").is_err());
        // Checksums name the file, not the tag.
        assert!(super::parse_checksum(&format!("{} *{ASSET_NAME}", "a".repeat(64)), ASSET_NAME).is_some());
    }

    #[test]
    fn a_two_part_title_keeps_the_three_part_tags_links() {
        // GitHub builds the release page and download links from the tag alone; the
        // title ("Shiraz 3.1") is only shown.
        let mut release = fixture(Source::GitHub, "v3.1.0");
        release.name = Some("Shiraz 3.1".into());
        let info = info(Source::GitHub, release, None).unwrap();
        assert_eq!(info.release_name, "Shiraz 3.1");
        assert_eq!(info.release_url, format!("{}/tag/v3.1.0", Source::GitHub.page()));
        let link = |name: &str| Some(format!("{}/download/v3.1.0/{name}", Source::GitHub.page()));
        assert_eq!(info.asset_url, link(ASSET_NAME));
        assert_eq!(info.checksums_url, link(CHECKSUMS_NAME));
        assert_eq!(info.latest_version, "3.1.0");
    }

    fn fixture(source: Source, tag: &str) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.into(),
            name: None,
            body: None,
            html_url: format!("{}/tag/{tag}", source.page()),
            draft: false,
            prerelease: false,
            assets: [ASSET_NAME, CHECKSUMS_NAME]
                .map(|name| GitHubAsset {
                    name: name.into(),
                    size: 42,
                    browser_download_url: format!("{}/download/{tag}/{name}", source.page()),
                })
                .into(),
        }
    }

    #[test]
    fn accepts_only_canonical_paired_older_versions() {
        for tag in [
            "0.5.0",
            "v0.05",
            "v00.5.0",
            "V0.5.0",
            "v0.5.0 ",
            "v0.5.0/../",
            "v0.5.0+local",
            "v0.5.1-beta",
            "v0.0.9",
            "v999.0.0",
            &format!("v{CURRENT_VERSION}"),
        ] {
            assert!(rollback_version(tag).is_err(), "{tag}");
        }
        assert!(rollback_version("v0.4.15").is_ok());
        // Shiraz 3.1: two-part tags are stable releases too, a patch of 0 only.
        assert!(rollback_version("v0.5").is_ok());
        assert_eq!(stable("v3.1"), stable("v3.1.0"));
        assert!(stable("v3.1").is_some());
        assert!(stable("v3").is_none());
        assert!(stable("v3.1.").is_none());
    }

    #[test]
    fn history_excludes_incomplete_drafts_and_duplicates_and_sorts_numerically() {
        let source = Source::GitHub;
        let mut input: Vec<_> = [
            "v0.4.15", "v0.5.0", "v0.4.15", "v0.0.10", "v0.5.1", "v0.5.2", "v0.5.3", "v0.5.4",
        ]
        .map(|tag| fixture(source, tag))
        .into();
        input[4].draft = true;
        input[5].prerelease = true;
        input[6].assets.pop();
        input[7].assets.remove(0);
        assert_eq!(
            eligible(source, input)
                .into_iter()
                .map(|i| i.latest_version)
                .collect::<Vec<_>>(),
            ["0.5.0", "0.4.15"]
        );
    }

    #[test]
    fn launcher_must_match_tag_and_core_stamp() {
        let core = b"MZ...VODKA-BUILD-ID:123456789abc-20261212000000;";
        let mut exe = core.to_vec();
        for c in "VS_VERSION_INFO\0\0".encode_utf16() {
            exe.extend(c.to_le_bytes());
        }
        for word in [0xfeef04bdu32, 0x10000, 5, 0, 5, 0] {
            exe.extend(word.to_le_bytes());
        }
        verify_pair("v0.5.0", core, &exe).unwrap();
        assert!(verify_pair("v0.5.1", core, &exe).is_err());
        exe[20] = b'f';
        assert!(verify_pair("v0.5.0", core, &exe).is_err());
        assert!(build_stamp(b"MZ...VODKA-BUILD-ID:dev;").is_err());
    }

    #[test]
    fn missing_or_null_title_and_notes_use_the_release_tag() {
        for nullable in [false, true] {
            let mut json = serde_json::json!({
                "tag_name":"v0.5.0", "draft":false, "prerelease":false,
                "html_url":"https://github.com/2archiver/Shiraz/releases/tag/v0.5.0"
            });
            if nullable {
                json["name"] = serde_json::Value::Null;
                json["body"] = serde_json::Value::Null;
            }
            let mut release: GitHubRelease = serde_json::from_value(json).unwrap();
            release.assets = fixture(Source::GitHub, "v0.5.0").assets;
            let result = info(Source::GitHub, release, None).unwrap();
            assert_eq!(result.release_name, "v0.5.0");
            assert_eq!(result.notes, "");
        }
    }

    #[test]
    #[ignore = "Live read-only request to the release host"]
    fn official_history_tags_are_usable() {
        for source in [Source::GitHub] {
            let history = list(source).unwrap();
            let first = history.first().expect("no eligible versions");
            let tag = format!("v{}", first.latest_version);
            let exact = release(source, Some(&tag)).unwrap();
            assert_eq!(first.asset_url, exact.asset_url);
            assert_eq!(first.checksums_url, exact.checksums_url);
            assert_eq!(first.asset_size, exact.asset_size);
            println!("{source:?}: {} releases through {tag}", history.len());
        }
    }
}
