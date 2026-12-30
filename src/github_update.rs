//! GitHub release assets use an independent HTTPS session without controller credentials.
use crate::{
    update::{self, Package},
    w,
};
use serde::Deserialize;
use std::{
    ffi::c_void,
    fs::{self, File},
    io::Write,
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Networking::WinHttp::*;

const NETWORK: &str = "GitHub request failed";
const INVALID: &str = "Invalid GitHub release";
const INTEGRITY: &str = "Update integrity check failed";
const SAVE: &str = "Cannot save update";
const API: &str = "api.github.com";
const CDN: &str = "release-assets.githubusercontent.com";
const REPO: &str = "/repos/maximpalych/Pulse/releases";

#[derive(Deserialize)]
struct Metadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize, Clone)]
struct Asset {
    name: String,
    id: u64,
    size: u64,
    state: String,
    digest: Option<String>,
}

#[derive(Clone)]
pub struct Release {
    pub version: String,
    manifest: Asset,
    setup: Asset,
}

fn parse(data: &[u8], current: &str) -> Result<Option<Release>, String> {
    let doc: Metadata = serde_json::from_slice(data).map_err(|_| INVALID)?;
    if doc.draft || doc.prerelease {
        return Err(INVALID.into());
    }
    let version = doc.tag_name.strip_prefix('v').ok_or(INVALID)?;
    if update::version(version).ok_or(INVALID)? <= update::version(current).ok_or(INVALID)? {
        return Ok(None);
    }
    let asset = |name: &str, limit: u64| -> Result<Asset, String> {
        let mut matches = doc.assets.iter().filter(|a| a.name == name);
        let a = matches.next().ok_or(INVALID)?;
        let hash = a
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .ok_or(INVALID)?;
        if matches.next().is_some()
            || a.id == 0
            || a.state != "uploaded"
            || !(1..=limit).contains(&a.size)
            || hash.len() != 64
            || !hash.bytes().all(|c| matches!(c,b'0'..=b'9'|b'a'..=b'f'))
        {
            return Err(INVALID.into());
        }
        Ok(a.clone())
    };
    let manifest = asset(update::MANIFEST, update::MAX_JSON)?;
    let setup = asset(&format!("Pulse-{version}-Setup.exe"), update::MAX_SETUP)?;
    if manifest.id == setup.id {
        return Err(INVALID.into());
    }
    Ok(Some(Release {
        version: version.into(),
        manifest,
        setup,
    }))
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: sole owner of a non-null synchronous WinHTTP handle.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn handle(h: *mut c_void) -> Result<Handle, String> {
    if h.is_null() {
        Err(NETWORK.into())
    } else {
        Ok(Handle(h))
    }
}
fn ensure(ok: i32) -> Result<(), String> {
    if ok == 0 {
        Err(NETWORK.into())
    } else {
        Ok(())
    }
}

fn cdn_path(location: &str) -> Option<&str> {
    let path = location.strip_prefix("https://")?.strip_prefix(CDN)?;
    (path.starts_with("/github-production-release-asset/")
        && path
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'\\' && b != b'#'))
    .then_some(path)
}

// Only the asset API may redirect, once. Never send API headers to the CDN.
fn validate_status(status: u32) -> Result<(), String> {
    match status {
        200 => Ok(()),
        403 | 429 => Err("GitHub access limited".into()),
        _ => Err(NETWORK.into()),
    }
}

fn request(
    host: &str,
    path: &str,
    asset: bool,
    limit: u64,
    output: &mut impl Write,
    deadline: Instant,
) -> Result<(), String> {
    let accept = if asset {
        "Accept: application/octet-stream\r\n"
    } else {
        "Accept: application/vnd.github+json\r\n"
    };
    let headers = w(accept);
    // SAFETY: synchronous WinHTTP with no callbacks. Input strings live through
    // calls and each read is bounded by the supplied stack buffer length.
    unsafe {
        let session = handle(WinHttpOpen(
            w(concat!("Pulse/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ))?;
        ensure(WinHttpSetTimeouts(session.0, 4000, 5000, 5000, 12000))?;
        let conn = handle(WinHttpConnect(session.0, w(host).as_ptr(), 443, 0))?;
        let req = handle(WinHttpOpenRequest(
            conn.0,
            w("GET").as_ptr(),
            w(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
        ))?;
        let disabled =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES;
        ensure(WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disabled as *const u32).cast(),
            4,
        ))?;
        ensure(WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            (headers.len() - 1) as u32,
            null(),
            0,
            0,
            0,
        ))?;
        ensure(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        ensure(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ))?;
        if status == 302 && asset && host == API {
            let mut location = [0u16; 8192];
            let mut size = 16384u32;
            ensure(WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                location.as_mut_ptr().cast(),
                &mut size,
                null_mut(),
            ))?;
            let url = String::from_utf16(&location[..size as usize / 2]).map_err(|_| NETWORK)?;
            return request(
                CDN,
                cdn_path(&url).ok_or(NETWORK)?,
                true,
                limit,
                output,
                deadline,
            );
        }
        validate_status(status)?;
        let mut bytes = [0u8; 16384];
        let mut total = 0;
        loop {
            if Instant::now() > deadline {
                return Err(NETWORK.into());
            }
            let mut n = 0;
            ensure(WinHttpReadData(
                req.0,
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                &mut n,
            ))?;
            if n == 0 {
                break;
            }
            total += u64::from(n);
            if total > limit {
                return Err(INTEGRITY.into());
            }
            output.write_all(&bytes[..n as usize]).map_err(|_| SAVE)?;
        }
        if asset && total != limit {
            return Err(INTEGRITY.into());
        }
    }
    Ok(())
}

fn latest(current: &str) -> Result<Option<Release>, String> {
    let mut json = Vec::new();
    request(
        API,
        &format!("{REPO}/latest"),
        false,
        512 * 1024,
        &mut json,
        Instant::now() + Duration::from_secs(30),
    )?;
    parse(&json, current)
}

pub fn check() -> Result<Option<Release>, String> {
    clean_expired(&std::env::temp_dir(), SystemTime::now());
    latest(env!("CARGO_PKG_VERSION"))
}

fn verify(path: &Path, asset: &Asset) -> Result<File, String> {
    let (file, len) = update::regular(path).ok_or(SAVE)?;
    if len != asset.size {
        return Err(INTEGRITY.into());
    }
    let hash = update::digest(&file).map_err(|_| INTEGRITY)?;
    if asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        != Some(hash.as_str())
    {
        return Err(INTEGRITY.into());
    }
    Ok(file)
}

const MARK: &str = ".pulse-staging";
const EXPIRES: Duration = Duration::from_secs(7 * 24 * 3600);

// Successful setup needs the files after Pulse exits. Also recover interrupted
// transfers. Only touch marked, expired download folders, never recurse.
fn clean_expired(temp: &Path, now: SystemTime) {
    let Some(_parent) = update::local_dirs(temp) else {
        return;
    };
    let Ok(entries) = fs::read_dir(temp) else {
        return;
    };
    for item in entries.flatten().take(8192) {
        let dir = item.path();
        let Some((pid, stamp)) = dir
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("PulseUpdate-"))
            .and_then(|n| n.split_once('-'))
        else {
            continue;
        };
        if pid.parse::<u32>().is_err() || stamp.parse::<u128>().is_err() {
            continue;
        }
        let Some(locks) = update::local_dirs(&dir) else {
            continue;
        };
        let mark = dir.join(MARK);
        let Some((mut f, n)) = update::regular(&mark) else {
            continue;
        };
        if !(5..=17).contains(&n)
            || f.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_none_or(|age| age < EXPIRES)
        {
            continue;
        }
        let mut v = String::new();
        if std::io::Read::read_to_string(&mut f, &mut v).is_err() || update::version(&v).is_none() {
            continue;
        }
        drop(f);
        for path in [
            dir.join(format!("Pulse-{v}-Setup.exe")),
            dir.join(update::MANIFEST),
            mark,
        ] {
            if matches!(path.try_exists(), Ok(false)) {
                continue;
            }
            // Close the non-share-delete verification handle before unlink.
            if update::regular(&path).is_none() {
                break;
            }
            if fs::remove_file(path).is_err() {
                break;
            }
        }
        drop(locks);
        let _ = fs::remove_dir(dir);
    }
}

fn stage(release: &Release, current: &str) -> Result<Package, String> {
    let temp = std::env::temp_dir();
    let _parent = update::local_dirs(&temp).ok_or(SAVE)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| SAVE)?
        .as_nanos();
    let dir = temp.join(format!("PulseUpdate-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).map_err(|_| SAVE)?;
    let _locks = update::local_dirs(&dir).ok_or(SAVE)?;
    let mut created = Vec::new();
    let result = (|| {
        let mark = dir.join(MARK);
        let mut owner = File::create_new(&mark).map_err(|_| SAVE)?;
        created.push(mark);
        owner
            .write_all(release.version.as_bytes())
            .map_err(|_| SAVE)?;
        drop(owner);
        let mut files = Vec::new();
        for asset in [&release.manifest, &release.setup] {
            let path = dir.join(&asset.name);
            let mut file = File::create_new(&path).map_err(|_| SAVE)?;
            created.push(path.clone());
            request(
                API,
                &format!("{REPO}/assets/{}", asset.id),
                true,
                asset.size,
                &mut file,
                Instant::now() + Duration::from_secs(120),
            )?;
            file.sync_all().map_err(|_| SAVE)?;
            drop(file);
            // Keep both handles locked until the normal local verifier takes over.
            files.push(verify(&path, asset)?);
        }
        let package =
            update::open_for(&dir.join(update::MANIFEST), current).map_err(|_| INTEGRITY)?;
        if package.version != release.version || package.path != dir.join(&release.setup.name) {
            return Err(INTEGRITY.into());
        }
        Ok(package)
    })();
    if result.is_err() {
        for file in created.into_iter().rev() {
            if fs::remove_file(file).is_err() {
                break;
            }
        }
        drop(_locks);
        let _ = fs::remove_dir(dir);
    }
    result
}

pub fn download(release: &Release) -> Result<Package, String> {
    stage(release, env!("CARGO_PKG_VERSION"))
}

// Only used for a cancelled download. A launched installer needs its files.
pub fn discard(package: Package) {
    let exe = package.path.clone();
    let Some(dir) = exe.parent() else { return };
    if dir.parent() != Some(std::env::temp_dir().as_path())
        || !dir
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with("PulseUpdate-"))
    {
        return;
    }
    let locks = update::local_dirs(dir);
    drop(package);
    if locks.is_some() {
        if fs::remove_file(&exe).is_ok() && fs::remove_file(dir.join(update::MANIFEST)).is_ok() {
            let _ = fs::remove_file(dir.join(MARK));
        }
        drop(locks);
        let _ = fs::remove_dir(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn stable_assets_only() {
        let asset = |name: &str, id: u64| json!({"id":id,"name":name,"size":128,"state":"uploaded","digest":format!("sha256:{}","a".repeat(64))});
        let release = json!({"tag_name":"v1.0.7","draft":false,"prerelease":false,
          "assets":[asset(update::MANIFEST,1),asset("Pulse-1.0.7-Setup.exe",2)]});
        let test = |doc: &serde_json::Value| parse(doc.to_string().as_bytes(), "1.0.6");
        assert_eq!(test(&release).unwrap().unwrap().version, "1.0.7");
        assert!(parse(release.to_string().as_bytes(), "1.0.7")
            .unwrap()
            .is_none());
        for (path, value) in [
            ("/assets/1/id", json!(1)),
            ("/draft", json!(true)),
            ("/prerelease", json!(true)),
            ("/tag_name", json!("v1.0.8-beta")),
            ("/assets/1/name", json!("../setup.exe")),
            ("/assets/1/digest", json!(null)),
            ("/assets/0/size", json!(16385)),
            ("/assets/1/size", json!(67108865)),
        ] {
            let mut doc = release.clone();
            *doc.pointer_mut(path).unwrap() = value;
            assert!(test(&doc).is_err());
        }
        let mut dup = release;
        dup["assets"]
            .as_array_mut()
            .unwrap()
            .push(asset(update::MANIFEST, 3));
        assert!(test(&dup).is_err());
    }
    #[test]
    fn cleanup_preserves_unrelated_files() {
        let root = std::env::temp_dir().join(format!("pulse-cleanup-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("PulseUpdate-12-1234567");
        fs::create_dir(&dir).unwrap();
        let manifest = dir.join(update::MANIFEST);
        let keep = dir.join("keep.txt");
        fs::write(&manifest, b"partial").unwrap();
        fs::write(&keep, b"user").unwrap();
        clean_expired(&root, SystemTime::now() + EXPIRES);
        assert!(manifest.exists());
        fs::write(dir.join(MARK), "1.0.7").unwrap();
        clean_expired(&root, SystemTime::now());
        assert!(manifest.exists());
        clean_expired(&root, SystemTime::now() + EXPIRES + Duration::from_secs(5));
        assert!(!manifest.exists());
        assert_eq!(fs::read(&keep).unwrap(), b"user");
        fs::remove_file(keep).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn limited_access_is_distinct_from_network_failure() {
        for code in [403, 429] {
            assert_eq!(validate_status(code).unwrap_err(), "GitHub access limited");
        }
        for code in [301, 302, 404, 500, 502, 503, 504] {
            assert_eq!(validate_status(code).unwrap_err(), NETWORK);
        }
        assert!(validate_status(200).is_ok());
    }
    #[test]
    fn strict_redirects() {
        let good="https://release-assets.githubusercontent.com/github-production-release-asset/1/abc?sig=abc%2F";
        assert!(cdn_path(good).is_some());
        for bad in [
            good.replace("https:", "http:"),
            good.replace(".com/", ".com.fake/"),
            good.replace(".com/", ".com@fake/"),
            good.replace("sig", "\nsig"),
            good.replace("sig", "\\sig"),
        ] {
            assert!(cdn_path(&bad).is_none());
        }
    }
    #[test]
    #[ignore = "Contacts GitHub and verifies the installer without executing it"]
    fn live_release() {
        let release = latest("1.0.4").unwrap().unwrap();
        let package = stage(&release, "1.0.4").unwrap();
        assert_eq!(package.version, release.version);
        let path = package.path.clone();
        discard(package);
        assert!(!path.exists());
    }
}
