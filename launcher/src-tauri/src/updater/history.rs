//! Release selection is repeated at install time. The UI supplies a tag, never URLs.
use super::*;
use serde::de::DeserializeOwned;

// The first release under this name. Earlier ones look for updates at an address
// that is gone and hold programs with other names, so they have to be installed by hand.
const FIRST_RELEASE: &str = "0.9.2-vram.1.3.0";

/// Says in the launcher's bytes which release it is, for [`verify_release`].
/// `scripts/build-release.ps1` checks that it is there.
static RELEASE_MARK: &str = concat!("VODKA-FIX-RELEASE:v", env!("CARGO_PKG_VERSION"), "-vram.", include_str!("../../../../FIX_VERSION"), ";");

/// A release tag of this fork: `v<VODKA version>-vram.<fix version>`.
pub(super) fn stable(tag: &str) -> Option<SemVer> {
    let version = parse_semver(tag)?;
    let fix = version.pre.strip_prefix("vram.")?;
    let numbers: Vec<&str> = fix.split('.').collect();
    let plain = |n: &&str| n.parse::<u32>().is_ok_and(|v| v.to_string() == **n);
    (numbers.len() == 3
        && numbers.iter().all(plain)
        && tag == format!("v{}.{}.{}-vram.{fix}", version.major, version.minor, version.patch))
    .then_some(version)
}

/// `0.9.2-vram.1.2.0` as the launcher shows it, `0.9.2-fix 1.2.0`.
fn shown(version: &str) -> String {
    version.replacen("-vram.", "-fix ", 1)
}

/// The tag of a version as the launcher shows it. [`stable`] checks the result.
fn tag_of(shown: &str) -> String {
    shown.replacen("-fix ", "-vram.", 1)
}

fn rollback_version(tag: &str) -> Result<SemVer> {
    older_release(tag, RELEASE_VERSION)
}

fn older_release(tag: &str, current: &str) -> Result<SemVer> {
    let version = stable(tag).context("Choose a release of this VODKA fork")?;
    ensure!(
        version >= parse_semver(FIRST_RELEASE).unwrap()
            && version < parse_semver(current).context("Invalid launcher version")?,
        "Choose an older VODKA release from v{} onward",
        shown(FIRST_RELEASE)
    );
    Ok(version)
}

pub(super) fn response_text(response: reqwest::blocking::Response, limit: u64) -> Result<String> {
    ensure!(allowed_response_url(response.url()), "Unexpected release host");
    let mut text = String::new();
    response.take(limit + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= limit,
        "Release response exceeds size limit"
    );
    Ok(text)
}

fn fetch<T: DeserializeOwned>(suffix: &str) -> Result<T> {
    let client = http_client(Duration::from_secs(20))?;
    let request = client.get(format!("{RELEASE_API}{suffix}")).header("Accept", "application/json");
    let name = RELEASE_HOST;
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

fn info(release: ReleaseMetadata, requested: Option<&str>) -> Result<UpdateInfo> {
    let tag = release.tag_name.as_str();
    ensure!(
        !release.draft && !release.prerelease && stable(tag).is_some(),
        "Expected a stable release"
    );
    if let Some(expected) = requested {
        ensure!(
            tag == expected,
            "Requested {expected}, but {} returned {tag}",
            RELEASE_HOST
        );
    }
    let page = RELEASE_PAGE;
    let release_url = format!("{page}/tag/{tag}");
    ensure!(release.html_url == release_url, "Unexpected release page");
    let asset = |name: &str| -> Result<&ReleaseAsset> {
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
    let update_available = is_newer(RELEASE_VERSION, tag);
    // With nothing newer, the files do not matter. The latest release can be one
    // from before 1.3.0, whose package has another name.
    let files = if requested.is_none() && !update_available {
        None
    } else {
        let (zip, sums) = (asset(ASSET_NAME)?, asset(CHECKSUMS_NAME)?);
        ensure!(
            (1..=MAX_RELEASE_ZIP).contains(&zip.size) && (1..=65536).contains(&sums.size),
            "Invalid release asset size"
        );
        Some((zip, sums))
    };
    Ok(UpdateInfo {
        current_version: DISPLAY_VERSION.to_owned(),
        update_available,
        latest_version: shown(&tag[1..]),
        release_name: release
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| tag.to_owned()),
        release_url,
        notes: release.body.unwrap_or_default(),
        asset_url: files.map(|(zip, _)| zip.browser_download_url.clone()),
        asset_size: files.map(|(zip, _)| zip.size),
        checksums_url: files.map(|(_, sums)| sums.browser_download_url.clone()),
        source: RELEASE_HOST.to_owned(),
    })
}

pub(super) fn release(tag: Option<&str>) -> Result<UpdateInfo> {
    // Used, so that the linker keeps it in one piece.
    std::hint::black_box(RELEASE_MARK);
    let suffix = match tag {
        Some(tag) => {
            ensure!(stable(tag).is_some(), "Invalid release tag");
            format!("/tags/{tag}")
        }
        None => "/latest".to_owned(),
    };
    info(fetch(&suffix)?, tag)
}

/// `version` is what the launcher's list shows, after a `v`.
pub(super) fn rollback(version: &str) -> Result<UpdateInfo> {
    let tag = tag_of(version);
    rollback_version(&tag)?;
    release(Some(&tag)).with_context(|| format!("Could not verify {version}"))
}

fn eligible(releases: Vec<ReleaseMetadata>, current: &str) -> Vec<UpdateInfo> {
    let mut versions = std::collections::BTreeMap::new();
    for release in releases {
        if let Ok(version) = older_release(&release.tag_name, current)
            && let tag = release.tag_name.clone()
            && let Ok(info) = info(release, Some(&tag))
        {
            versions.entry(version).or_insert(info);
        }
    }
    versions.into_values().rev().collect()
}

pub fn previous_releases() -> Result<Vec<UpdateInfo>> {
    Ok(eligible(fetch("?limit=100")?, RELEASE_VERSION))
}

// The checksum authenticates the ZIP against the release metadata. Check the
// actual payload as well to catch mislabelled or mixed release artifacts.
pub(super) fn build_stamp(exe: &[u8]) -> Result<&[u8]> {
    ensure!(exe.starts_with(b"MZ"), "Not a VODKA executable");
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
                "Conflicting VODKA build IDs"
            );
            stamp = Some(id);
        }
    }
    stamp.context("Missing VODKA build ID")
}

// A suffix alone does not prove this is a self-update artifact. The runner
// also carries a build ID, so require the launcher's config filename as well.
pub(super) fn launcher_backup(bytes: &[u8]) -> bool {
    const CONFIG: &[u8] = b"launcher-config.json";
    build_stamp(bytes).is_ok() && bytes.windows(CONFIG.len()).any(|word| word == CONFIG)
}

pub(super) fn verify_pair(tag: &str, core: &[u8], launcher: &[u8]) -> Result<()> {
    let version = stable(&tag_of(tag)).context("Invalid release tag")?;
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

/// A package published under another version's tag would install, and then be
/// offered again at every start.
pub(super) fn verify_release(version: &str, launcher: &[u8]) -> Result<()> {
    let mark = format!("VODKA-FIX-RELEASE:v{};", tag_of(version));
    ensure!(
        launcher.windows(mark.len()).any(|bytes| bytes == mark.as_bytes()),
        "The download is not VODKA v{version}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(tag: &str) -> ReleaseMetadata {
        ReleaseMetadata {
            tag_name: tag.into(),
            name: None,
            body: None,
            html_url: format!("{}/tag/{tag}", RELEASE_PAGE),
            draft: false,
            prerelease: false,
            assets: [ASSET_NAME, CHECKSUMS_NAME]
                .map(|name| ReleaseAsset {
                    name: name.into(),
                    size: 42,
                    browser_download_url: format!("{}/download/{tag}/{name}", RELEASE_PAGE),
                })
                .into(),
        }
    }

    #[test]
    fn accepts_only_canonical_paired_older_versions() {
        for tag in [
            "0.9.2-vram.1.2.0",
            "v0.9-vram.1.2.0",
            "v00.9.2-vram.1.2.0",
            "V0.9.2-vram.1.2.0",
            "v0.9.2-vram.1.2.0 ",
            "v0.9.2-vram.1.2.0/../",
            "v0.9.2-vram.1.2.0+local",
            "v0.9.2",
            "v0.9.2-fix 1.2.0",
            "v0.9.0-vram.1.1.2",
            // Released under the old name.
            "v0.9.2-vram.1.2.0",
            "v0.9.2-vram.1.2.3",
            "v999.0.0-vram.1.2.0",
            &format!("v{RELEASE_VERSION}"),
        ] {
            assert!(rollback_version(tag).is_err(), "{tag}");
        }
        assert!(older_release("v0.9.2-vram.1.3.0", "0.9.2-vram.1.3.1").is_ok());
        assert!(older_release("v0.9.2-vram.1.3.1", "0.9.2-vram.1.3.1").is_err());
    }

    #[test]
    fn versions_are_shown_with_the_name_of_this_build_and_lead_back_to_their_tag() {
        assert_eq!(shown(RELEASE_VERSION), DISPLAY_VERSION);
        assert_eq!(tag_of(&format!("v{DISPLAY_VERSION}")), format!("v{RELEASE_VERSION}"));
        // The text of the list, not a tag, is what the launcher sends back.
        for text in ["v0.9.2-fix 1.2.0/../x", "v0.9.2-fix 1.2.0-fix 1.2.0", "v0.9.2-fix  1.2.0", "", "latest"] {
            assert!(rollback_version(&tag_of(text)).is_err(), "{text}");
        }
    }

    #[test]
    fn only_a_later_release_of_this_fork_is_an_update() {
        let found = |tag: &str| info(fixture(tag), None).map(|i| i.update_available);
        assert!(!found(&format!("v{RELEASE_VERSION}")).unwrap());
        assert!(!found("v0.9.0-vram.1.1.2").unwrap());
        assert!(!found("v0.9.2-vram.1.2.0").unwrap());
        let now = parse_semver(CURRENT_VERSION).unwrap();
        let later = format!("{}.{}.{}", now.major, now.minor, now.patch + 1);
        assert!(found(&format!("v{CURRENT_VERSION}-vram.999.0.0")).unwrap());
        assert!(found(&format!("v{later}-vram.0.0.1")).unwrap());
        assert!(is_newer("0.9.2-vram.1.9.0", "v0.9.2-vram.1.10.0"));
        // The package had another name before 1.3.0. That matters only for a download.
        let renamed = |tag: &str| {
            let mut release = fixture(tag);
            release.assets[0].name = "vodka-win64.zip".into();
            info(release, None)
        };
        let old = renamed("v0.9.2-vram.1.2.3").unwrap();
        assert!(!old.update_available && old.asset_url.is_none());
        assert!(renamed(&format!("v{CURRENT_VERSION}-vram.999.0.0")).is_err());
        // The original's own versions are no release of this fork.
        assert!(found("v9.9.9").is_err());
        let next = info(fixture(&format!("v{later}-vram.0.0.1")), None).unwrap();
        assert_eq!((next.latest_version, next.current_version), (format!("{later}-fix 0.0.1"), DISPLAY_VERSION.to_owned()));
    }

    #[test]
    fn a_package_under_another_versions_tag_is_refused() {
        // The mark is in the program itself, not only in this test.
        let own = fs::read(std::env::current_exe().unwrap()).unwrap();
        verify_release(DISPLAY_VERSION, &own).unwrap();
        assert!(RELEASE_MARK.contains(RELEASE_VERSION));
        let launcher = b"MZ..VODKA-FIX-RELEASE:v0.9.2-vram.1.2.1;..";
        verify_release("0.9.2-fix 1.2.1", launcher).unwrap();
        for other in ["0.9.2-fix 1.2.2", "0.9.2-fix 1.2.10", "0.9.2-fix 1.2", "0.9.3-fix 1.2.1"] {
            assert!(verify_release(other, launcher).is_err(), "{other}");
        }
    }

    #[test]
    fn history_excludes_incomplete_drafts_and_duplicates_and_sorts_numerically() {
        let mut input: Vec<_> = [
            "v0.9.2-vram.1.3.0", "v0.9.2-vram.1.9.0", "v0.9.2-vram.1.10.0", "v0.9.2-vram.1.3.0",
            "v0.9.2-vram.1.2.3", "v0.9.0-vram.1.1.2", "v0.9.2", "v0.4.15", "v0.9.2-vram.2.0.0",
        ]
        .map(|tag| fixture(tag))
        .into();
        let names = |list| eligible(list, "0.9.2-vram.2.0.0").into_iter().map(|i| i.latest_version).collect::<Vec<_>>();
        assert_eq!(names(std::mem::take(&mut input)), ["0.9.2-fix 1.10.0", "0.9.2-fix 1.9.0", "0.9.2-fix 1.3.0"]);
        let broken: [fn(&mut ReleaseMetadata); 4] = [
            |r| r.draft = true,
            |r| r.prerelease = true,
            |r| drop(r.assets.pop()),
            |r| drop(r.assets.remove(0)),
        ];
        for spoil in broken {
            let mut release = fixture("v0.9.2-vram.1.3.0");
            spoil(&mut release);
            assert!(names(vec![release]).is_empty());
        }
    }

    #[test]
    fn mirror_must_match_requested_tag_and_all_urls() {
        let tag = "v0.9.2-vram.1.2.0";
        assert!(info(fixture(tag), Some(tag)).is_ok());
        assert!(info(fixture(tag), Some("v0.9.2-vram.1.2.1")).is_err());
        let mut bad = fixture(tag);
        bad.assets[1].browser_download_url = format!("https://git.vodka.build/ClemEsBot1/vodka-continued/releases/download/{tag}/{CHECKSUMS_NAME}");
        assert!(info(bad, Some(tag)).is_err());
        let mut dup = fixture(tag);
        dup.assets.push(fixture(tag).assets.remove(0));
        assert!(info(dup, Some(tag)).is_err());
    }

    #[test]
    fn launcher_must_match_tag_and_core_stamp() {
        let core = b"MZ...VODKA-BUILD-ID:123456789abc-20261212000000;";
        let mut exe = core.to_vec();
        for c in "VS_VERSION_INFO\0\0".encode_utf16() {
            exe.extend(c.to_le_bytes());
        }
        for word in [0xfeef04bdu32, 0x10000, 9, 2 << 16, 9, 2 << 16] {
            exe.extend(word.to_le_bytes());
        }
        verify_pair("v0.9.2-fix 1.2.0", core, &exe).unwrap();
        // Another VODKA version in the launcher's own resource.
        let at = exe.len() - 4;
        exe[at] ^= 1;
        assert!(verify_pair("v0.9.2-fix 1.2.0", core, &exe).is_err());
        exe[at] ^= 1;
        exe[20] = b'f';
        assert!(verify_pair("v0.9.2-fix 1.2.0", core, &exe).is_err());
        assert!(build_stamp(b"MZ...VODKA-BUILD-ID:dev;").is_err());
    }

    #[test]
    fn missing_or_null_title_and_notes_use_the_release_tag() {
        for nullable in [false, true] {
            let mut json = serde_json::json!({
                "tag_name":"v0.9.2-vram.1.2.0", "draft":false, "prerelease":false,
                "html_url":"https://git.gtahub.st/ClemEsBot1/vodka-continued/releases/tag/v0.9.2-vram.1.2.0"
            });
            if nullable {
                json["name"] = serde_json::Value::Null;
                json["body"] = serde_json::Value::Null;
            }
            let mut release: ReleaseMetadata = serde_json::from_value(json).unwrap();
            release.assets = fixture("v0.9.2-vram.1.2.0").assets;
            let result = info(release, None).unwrap();
            assert_eq!(result.release_name, "v0.9.2-vram.1.2.0");
            assert_eq!(result.notes, "");
        }
    }

    #[test]
    #[ignore = "Live read-only request to GTA Hub"]
    fn gtahub_history_and_exact_tags_are_usable() {
        let history = previous_releases().unwrap();
        // Empty until a second release with an updater is out.
        let Some(first) = history.first() else { return };
        let tag = tag_of(&format!("v{}", first.latest_version));
        let exact = release(Some(&tag)).unwrap();
        assert_eq!(first.asset_url, exact.asset_url);
        assert_eq!(first.checksums_url, exact.checksums_url);
        assert_eq!(first.asset_size, exact.asset_size);
    }
}
