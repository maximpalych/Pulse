//! Replicate existing CMS envelopes over an authenticated SSH connection.
//! Neither plaintext backups nor decryption keys enter the monitor.
use crate::update::{digest, local_dirs, regular};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

type Result<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "Некорректный список резервных копий";
const LOCAL: &str = "Проверьте папку резервных копий";
const DAMAGED: &str = "Резервная копия не прошла проверку";
const LIMIT: usize = 1024 * 1024;

fn remote_path(path: &str) -> bool {
    path.len() <= 384
        && path.starts_with('/')
        && path[1..].split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
}

fn timestamp(s: &str) -> bool {
    s.len() == 10 && !s.starts_with('0') && s.bytes().all(|n| n.is_ascii_digit())
}

fn manifest(bytes: &[u8]) -> Result<BTreeMap<&str, &str>> {
    if bytes.len() > 65536 {
        return Err(INVALID);
    }
    let mut copies = BTreeMap::new();
    for line in std::str::from_utf8(bytes)
        .map_err(|_| INVALID)?
        .lines()
        .filter(|x| !x.trim().is_empty())
    {
        let mut fields = line.split_ascii_whitespace();
        let hash = fields.next().ok_or(INVALID)?;
        let time = fields
            .next()
            .and_then(|s| s.strip_suffix(".cms"))
            .filter(|t| timestamp(t))
            .ok_or(INVALID)?;
        if fields.next().is_some()
            || hash.len() != 64
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
            || copies.insert(time, hash).is_some()
        {
            return Err(INVALID);
        }
    }
    Ok(copies)
}

// Check the DER ContentInfo length and id-envelopedData OID, not just the file extension.
fn envelope(data: &[u8]) -> bool {
    if !(21..=LIMIT).contains(&data.len()) || data[0] != 0x30 {
        return false;
    }
    let (offset, size) = match data[1] {
        n @ 0..=127 => (2, n as usize),
        n @ 129..=131 => {
            let end = 2 + usize::from(n - 128);
            let len = data[2..end]
                .iter()
                .fold(0usize, |x, b| (x << 8) + usize::from(*b));
            (end, len)
        }
        _ => return false,
    };
    offset + size == data.len()
        && data[offset..].starts_with(b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x07\x03\xa0")
}

fn verified(data: &[u8], hash: &str) -> bool {
    envelope(data) && digest(data).is_ok_and(|s| s.eq_ignore_ascii_case(hash))
}

// Keep the verified file open without share-delete until the router has acknowledged it.
fn checked(path: &Path, hash: &str) -> Result<Option<File>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(LOCAL),
        Ok(_) => {}
    }
    let (mut file, len) = regular(path).ok_or(LOCAL)?;
    if len > LIMIT as u64 {
        return Err(LOCAL);
    }
    let mut bytes = Vec::with_capacity(len as usize);
    file.read_to_end(&mut bytes).map_err(|_| LOCAL)?;
    Ok(verified(&bytes, hash).then_some(file))
}

fn install(path: &Path, bytes: &[u8], hash: &str) -> Result<File> {
    if !verified(bytes, hash) {
        return Err(DAMAGED);
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|_| LOCAL)?;
    let result = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    if result.and_then(|_| fs::rename(&tmp, path)).is_err() {
        let _ = fs::remove_file(tmp);
        return Err(LOCAL);
    }
    checked(path, hash)?.ok_or(DAMAGED)
}

fn prune(dir: &Path, kept: &[&str]) -> Result<()> {
    let mut older = vec![];
    for item in fs::read_dir(dir).map_err(|_| LOCAL)? {
        let item = item.map_err(|_| LOCAL)?;
        let name = item.file_name();
        let Some(t) = name
            .to_str()
            .and_then(|s| s.strip_prefix("auto-"))
            .and_then(|s| s.strip_suffix(".cms"))
        else {
            continue;
        };
        if timestamp(t) && !kept.contains(&t) && regular(&item.path()).is_some() {
            older.push(item.path());
        }
    }
    older.sort_unstable();
    for path in older.into_iter().rev().skip(10 - kept.len()) {
        fs::remove_file(path).map_err(|_| LOCAL)?;
    }
    Ok(())
}

pub fn sync(url: &str, key: &str, remote_dir: &str, remote_ack: &str, local: &Path) -> Result<()> {
    if !remote_path(remote_dir)
        || !remote_path(remote_ack)
        || remote_ack == format!("{remote_dir}/index")
    {
        return Err(INVALID);
    }
    let exec = |cmd: &str| {
        if crate::lifecycle::stopping() {
            return Err(LOCAL);
        }
        crate::ssh::exec(url, key, cmd, &[], 15)
    };
    let read = |name: &str, limit: usize| {
        exec(&format!(
            "f='{remote_dir}/{name}'; test -f \"$f\" && test ! -L \"$f\" && head -c {} \"$f\"",
            limit + 1
        ))
    };
    let index = read("index", 65536)?;
    let copies = manifest(&index)?;
    let Some((&latest, _)) = copies.last_key_value() else {
        return Ok(());
    };
    let _parent = local_dirs(local.parent().ok_or(LOCAL)?).ok_or(LOCAL)?;
    if !local.exists() {
        fs::create_dir(local).map_err(|_| LOCAL)?;
    }
    let _locked = local_dirs(local).ok_or(LOCAL)?;
    let mut held = Vec::new();
    let mut kept = Vec::new();
    for (&t, &hash) in copies.iter().rev().take(7) {
        let path = local.join(format!("auto-{t}.cms"));
        held.push(match checked(&path, hash)? {
            Some(file) => file,
            None => install(&path, &read(&format!("{t}.cms"), LIMIT)?, hash)?,
        });
        kept.push(t);
    }
    // Serialize competing clients, never move the acknowledged timestamp backwards.
    let cmd = format!(
        r#"set -eu
umask 077
cd '{remote_dir}'
exec 8<.
flock -xn 8
test "$(sha256sum index | cut -d ' ' -f1)" = '{expected}'
f='{remote_ack}'
test ! -L "$f"
old=0
if test -e "$f"; then test -f "$f"; old=$(head -c 12 "$f"); test "${{#old}}" -le 10; fi
case "$old" in ''|*[!0-9]*) exit 1;; esac
if test "$old" -lt {latest}; then
  tmp=$(mktemp "$f.XXXXXX")
  trap 'rm -f "$tmp"' EXIT
  echo {latest} >"$tmp"
  mv -f "$tmp" "$f"
fi"#,
        expected = digest(index.as_slice())?
    );
    exec(&cmd)?;
    prune(local, &kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_command_syntax() {
        assert!(remote_path("/etc/example/backups"));
        for bad in [
            "",
            "relative",
            "/tmp/../foo",
            "/tmp/foo\n",
            "/tmp/a'b",
            "/tmp/$file",
            "//share",
        ] {
            assert!(!remote_path(bad))
        }
    }
    #[test]
    fn strict_index() {
        let sha = "a".repeat(64);
        let line = format!("{sha}  1700000000.cms\n");
        assert_eq!(manifest(line.as_bytes()).unwrap()["1700000000"], sha);
        assert!(manifest(line.repeat(2).as_bytes()).is_err());
        assert!(manifest(line.replace(".cms", "/x.cms").as_bytes()).is_err());
        assert!(manifest(&line.as_bytes()[1..]).is_err());
    }
    #[test]
    fn checks_digest_and_envelope() {
        let mut bytes =
            b"\x30\x13\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x07\x03\xa0\x06abcdef".to_vec();
        let hash = digest(bytes.as_slice()).unwrap();
        assert!(verified(&bytes, &hash));
        bytes[20] ^= 1;
        assert!(!verified(&bytes, &hash));
        bytes[12] = 1;
        assert!(!envelope(&bytes));
        assert!(!envelope(&bytes[..20]));
    }
}
