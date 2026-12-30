//! Local integrity check only. A matching manifest does not prove publisher identity.
use serde::Deserialize;
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ, FILE_SHARE_WRITE,
};

pub(crate) const MANIFEST: &str = "Pulse-update.json";
pub(crate) const MAX_JSON: u64 = 16 * 1024;
pub(crate) const MAX_SETUP: u64 = 64 * 1024 * 1024;
const LOCAL: &str = "Выберите Pulse-update.json на локальном диске";
const INVALID: &str = "Некорректное описание обновления";
const OLD: &str = "Эта версия Pulse уже установлена или устарела";
const MISSING: &str = "Файл установки недоступен";
const CHANGED: &str = "Размер или SHA-256 файла установки не совпадает";
const HASH_ERROR: &str = "Не удалось вычислить SHA-256";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: String,
    file: String,
    size: u64,
    sha256: String,
}

pub(crate) fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let p = parts.next()?;
        if (p.len() > 1 && p.starts_with('0')) || !p.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        // Windows PE versions store each component in one 16-bit word.
        *n = p.parse::<u16>().ok()?.into();
    }
    parts.next().is_none().then_some(numbers)
}

fn parse_for(data: &[u8], current: &str) -> Result<Manifest, &'static str> {
    let m: Manifest = serde_json::from_slice(data).map_err(|_| INVALID)?;
    let v = version(&m.version).ok_or(INVALID)?;
    if m.file != format!("Pulse-{}-Setup.exe", m.version)
        || !(1..=MAX_SETUP).contains(&m.size)
        || m.sha256.len() != 64
        || !m
            .sha256
            .bytes()
            .all(|c| matches!(c,b'0'..=b'9'|b'a'..=b'f'))
    {
        return Err(INVALID);
    }
    if v <= version(current).ok_or(INVALID)? {
        return Err(OLD);
    }
    Ok(m)
}

// Hold each directory without FILE_SHARE_DELETE until both files have been read.
pub(crate) fn local_dirs(path: &Path) -> Option<Vec<File>> {
    let mut parts = path.components();
    let Component::Prefix(prefix) = parts.next()? else {
        return None;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return None;
    };
    if parts.next() != Some(Component::RootDir) {
        return None;
    }
    let drive = [letter as u16, 58, 92, 0];
    // SAFETY: stack-owned, nul-terminated drive root, no pointer retained.
    // Removable, fixed or RAM disk. Exclude mapped network drives.
    if !matches!(unsafe { GetDriveTypeW(drive.as_ptr()) }, 2 | 3 | 6) {
        return None;
    }
    let mut current = PathBuf::from(format!("{}:\\", letter as char));
    let mut dirs = Vec::new();
    for part in parts {
        let Component::Normal(name) = part else {
            return None;
        };
        if dirs.len() >= 128 || name.to_string_lossy().contains(':') {
            return None;
        }
        current.push(name);
        let dir = OpenOptions::new()
            .access_mode(0)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(&current)
            .ok()?;
        let meta = dir.metadata().ok()?;
        if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
        dirs.push(dir);
    }
    Some(dirs)
}

pub(crate) fn regular(path: &Path) -> Option<(File, u64)> {
    let f = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    // SAFETY: integer-only output record. The File remains open during the call.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let meta = f.metadata().ok()?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
    {
        return None;
    }
    Some((f, meta.len()))
}

pub(crate) fn digest(mut input: impl Read) -> Result<String, &'static str> {
    use sha2::{Digest, Sha256};
    let mut state = Sha256::new();
    let mut buf = [0; 16384];
    loop {
        match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => state.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(HASH_ERROR),
        }
    }
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in state.finalize() {
        write!(hex, "{byte:02x}").map_err(|_| HASH_ERROR)?;
    }
    Ok(hex)
}

const VERSION_MISMATCH: &str = "Версия установщика не совпадает с описанием";

// The manifest hash detects a corrupt copy, but says nothing about whether
// a packager accidentally included an older installer under a new name.
fn installer_version(path: &Path) -> Option<[u32; 4]> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FFI_SIGNATURE,
        VS_FIXEDFILEINFO,
    };
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut ignored = 0;
    // SAFETY: name and version buffer live through the synchronous calls.
    // The returned resource pointer is checked against this buffer before use.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), &mut ignored);
        if !(1..=4 * 1024 * 1024).contains(&size) {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(name.as_ptr(), 0, size, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut ptr = std::ptr::null_mut();
        let mut len = 0;
        let root = [b'\\' as u16, 0];
        let bytes = std::mem::size_of::<VS_FIXEDFILEINFO>();
        if VerQueryValueW(buf.as_ptr().cast(), root.as_ptr(), &mut ptr, &mut len) == 0
            || (len as usize) < bytes
            || (ptr as usize).wrapping_sub(buf.as_ptr() as usize) > buf.len().checked_sub(bytes)?
        {
            return None;
        }
        let info = ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        if info.dwSignature != VS_FFI_SIGNATURE as u32 {
            return None;
        }
        let (ms, ls) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some([ms >> 16, ms & 65535, ls >> 16, ls & 65535])
    }
}

pub struct Package {
    pub path: PathBuf,
    pub version: String,
    _locks: Vec<File>,
    _installer: File,
}
#[cfg(test)]
fn verify(path: &Path) -> Result<PathBuf, &'static str> {
    open(path).map(|p| p.path)
}
pub fn open(path: &Path) -> Result<Package, &'static str> {
    open_for(path, env!("CARGO_PKG_VERSION"))
}
pub(crate) fn open_for(path: &Path, current: &str) -> Result<Package, &'static str> {
    if path.file_name().is_none_or(|n| n != MANIFEST) {
        return Err(LOCAL);
    }
    let folder = path.parent().ok_or(LOCAL)?;
    let _locks = local_dirs(folder).ok_or(LOCAL)?;
    let (manifest, len) = regular(path).ok_or(LOCAL)?;
    if !(1..=MAX_JSON).contains(&len) {
        return Err(INVALID);
    }
    let mut json = vec![0; len as usize];
    (&manifest).read_exact(&mut json).map_err(|_| INVALID)?;
    let m = parse_for(&json, current)?;
    let setup = folder.join(m.file);
    let (installer, len) = regular(&setup).ok_or(MISSING)?;
    if len != m.size {
        return Err(CHANGED);
    }
    if digest(&installer)? != m.sha256 {
        return Err(CHANGED);
    }
    let [major, minor, patch] = version(&m.version).ok_or(INVALID)?;
    if installer_version(&setup) != Some([major, minor, patch, 0]) {
        return Err(VERSION_MISMATCH);
    }
    Ok(Package {
        path: setup,
        version: m.version,
        _locks,
        _installer: installer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(data: &[u8]) -> Result<Manifest, &'static str> {
        parse_for(data, env!("CARGO_PKG_VERSION"))
    }
    #[test]
    #[ignore = "Requires the compiled installer and PULSE_TEST_MANIFEST"]
    fn built_installer() {
        let path = std::env::var_os("PULSE_TEST_MANIFEST").expect("missing installer manifest");
        let path = Path::new(&path);
        let package = open_for(path, "0.9.0").unwrap();
        assert_eq!(package.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(verify(path), Err(OLD));
        assert!(OpenOptions::new().write(true).open(package.path).is_err());
    }
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    fn manifest(v: &str) -> serde_json::Value {
        serde_json::json!({"version":v,"file":format!("Pulse-{v}-Setup.exe"),"size":3,"sha256":ABC})
    }
    #[test]
    fn exact_version_and_schema() {
        assert_eq!(digest(&b"abc"[..]).unwrap(), ABC);
        assert_eq!(version("65535.0.0"), Some([65535, 0, 0]));
        assert!(version("1.10.0") > version("1.9.9"));
        for bad in [
            "",
            "1.2",
            "192.0.2.1",
            "1.02.3",
            "+1.2.3",
            "1.2.3a",
            "1..2",
            "1.2.65536",
            "65536.0.0",
            "1.2.4294967296",
        ] {
            assert!(version(bad).is_none());
        }
        for v in [env!("CARGO_PKG_VERSION"), "0.0.0"] {
            assert_eq!(parse(manifest(v).to_string().as_bytes()).err(), Some(OLD));
        }
        for (k, v) in [
            ("size", serde_json::json!(3.0)),
            ("size", serde_json::json!(MAX_SETUP + 1)),
            ("file", "../setup.exe".into()),
            ("file", "setup.exe:run".into()),
            ("sha256", ABC.to_uppercase().into()),
            ("extra", true.into()),
        ] {
            let mut m = manifest("999.0.1");
            m[k] = v;
            assert_eq!(parse(m.to_string().as_bytes()).err(), Some(INVALID));
        }
        assert_eq!(
            verify(Path::new(r"\\server\share\Pulse-update.json")),
            Err(LOCAL)
        );
        assert_eq!(verify(Path::new("Pulse-update.json")), Err(LOCAL));
    }
    #[test]
    fn digest_stream_boundaries() {
        use std::io::{Cursor, Error, ErrorKind};
        let data = vec![b'a'; 16426];
        let split = Cursor::new(&data[..1]).chain(Cursor::new(&data[1..]));
        assert_eq!(
            digest(split).unwrap(),
            "324eab369059800f9ae1bf74df48d5589fe4293ac431ae3c7451853339ac2a99"
        );
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(Error::from(ErrorKind::UnexpectedEof))
            }
        }
        assert_eq!(digest(Broken), Err(HASH_ERROR));
    }
    #[test]
    fn local_package() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("update-test-{}", std::process::id()));
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::create_dir(&dir).unwrap();
        let m = manifest("999.0.1");
        let p = dir.join(MANIFEST);
        let exe = dir.join(m["file"].as_str().unwrap());
        fs::write(&p, m.to_string()).unwrap();
        fs::write(&exe, b"abc").unwrap();
        assert_eq!(verify(&p), Err(VERSION_MISMATCH));
        fs::write(&exe, b"abd").unwrap();
        assert_eq!(verify(&p), Err(CHANGED));
        fs::write(&exe, b"ab").unwrap();
        assert_eq!(verify(&p), Err(CHANGED));
        let second = dir.join("other.exe");
        fs::hard_link(&exe, &second).unwrap();
        assert_eq!(verify(&p), Err(MISSING));
        fs::remove_file(second).unwrap();
        fs::write(&p, vec![0; MAX_JSON as usize + 1]).unwrap();
        assert_eq!(verify(&p), Err(INVALID));
        fs::remove_file(p).unwrap();
        fs::remove_file(exe).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
