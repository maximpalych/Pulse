//! Convert only the freshly exported server archive, entirely in memory.
use p12_keystore::{KeyStore, KeyStoreEntry, Pkcs12ImportPolicy};
use rustls::{
    client::{danger::ServerCertVerifier, WebPkiServerVerifier},
    pki_types::{PrivatePkcs8KeyDer, UnixTime},
    RootCertStore,
};
use zeroize::Zeroizing;

const FAIL: &str = "Не удалось проверить сертификат и ключ MikroTik";
pub struct Pair {
    pub cert: String,
    pub key: Zeroizing<String>,
}

pub fn convert(data: &[u8], phrase: &str, root: &[u8], host: &str) -> Result<Pair, &'static str> {
    let store = KeyStore::from_pkcs12(data, phrase, Pkcs12ImportPolicy::Strict)
        .map_err(|_| "Ошибка импорта PKCS#12")?;
    let mut chains = store.entries().filter_map(|(_, entry)| match entry {
        KeyStoreEntry::PrivateKeyChain(chain) => Some(chain),
        _ => None,
    });
    let chain = chains.next().ok_or(FAIL)?;
    if chains.next().is_some() {
        return Err(FAIL);
    }
    let der = chain.certs().first().ok_or(FAIL)?.as_der();
    let key = chain.key().as_der();
    let provider = crate::mihomo::crypto_provider();
    let mut roots = RootCertStore::empty();
    roots.add(root.into()).map_err(|_| FAIL)?;
    let verifier = WebPkiServerVerifier::builder_with_provider(roots.into(), provider)
        .build()
        .map_err(|_| FAIL)?;
    verifier
        .verify_server_cert(
            &der.into(),
            &[],
            &host.try_into().map_err(|_| FAIL)?,
            &[],
            UnixTime::now(),
        )
        .map_err(|_| FAIL)?;
    let private = PrivatePkcs8KeyDer::from(key);
    let signer =
        rustls::crypto::ring::sign::any_supported_type(&private.into()).map_err(|_| FAIL)?;
    let pair = rustls::sign::CertifiedKey::new(vec![der.to_vec().into()], signer);
    pair.keys_match().map_err(|_| FAIL)?;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::fmt::Write;
    let mut out = Zeroizing::new(String::with_capacity(key.len() * 2 + 128));
    let label = "PRIVATE KEY";
    writeln!(out, "-----BEGIN {label}-----").unwrap();
    for line in key.chunks(48) {
        STANDARD.encode_string(line, &mut out);
        out.push('\n');
    }
    writeln!(out, "-----END {label}-----").unwrap();
    Ok(Pair {
        cert: pem::encode(&pem::Pem::new("CERTIFICATE", der)),
        key: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_conversion() {
        use p12_keystore::{Certificate, PrivateKey, PrivateKeyChain};
        use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
        let mut p = CertificateParams::default();
        p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        let ca = CertifiedIssuer::self_signed(p, KeyPair::generate().unwrap()).unwrap();
        let leaf = KeyPair::generate().unwrap();
        let mut p = CertificateParams::new(vec!["example.org".to_string()]).unwrap();
        p.distinguished_name
            .push(rcgen::DnType::OrganizationName, "Test");
        let cert = p.signed_by(&leaf, &ca).unwrap();
        let make = |k: &KeyPair| {
            let chain = PrivateKeyChain::new(
                vec![1u8, 2, 3],
                PrivateKey::from_der(&k.serialize_der()).unwrap(),
                [
                    Certificate::from_der(cert.der()).unwrap(),
                    Certificate::from_der(ca.der()).unwrap(),
                ],
            );
            let mut store = KeyStore::new();
            store.add_entry("test", KeyStoreEntry::PrivateKeyChain(chain));
            store.writer("test").write().unwrap()
        };
        let bytes = make(&leaf);
        let pair = convert(&bytes, "test", ca.der(), "example.org").unwrap();
        assert_eq!(
            pem::parse(pair.key.as_bytes()).unwrap().contents(),
            leaf.serialize_der()
        );
        assert!(convert(&bytes, "wrong", ca.der(), "example.org").is_err());
        assert!(convert(&bytes, "test", ca.der(), "example.net").is_err());
        assert!(convert(
            &make(&KeyPair::generate().unwrap()),
            "test",
            ca.der(),
            "example.org"
        )
        .is_err());
    }
    #[test]
    #[ignore = "Requires disposable PKCS#12 fixture in PULSE_PFX_DIR"]
    fn windows_pfx() {
        let path = std::path::PathBuf::from(std::env::var_os("PULSE_PFX_DIR").unwrap());
        let bytes = std::fs::read(path.join("test.p12")).unwrap();
        let root = pem::parse(std::fs::read(path.join("ca.crt")).unwrap()).unwrap();
        let pass = std::env::var("PULSE_PFX_PASS").unwrap();
        let pair = convert(&bytes, &pass, root.contents(), "127.0.0.1").unwrap();
        assert_eq!(
            pem::parse(&pair.cert).unwrap().contents(),
            pem::parse(std::fs::read(path.join("test.crt")).unwrap())
                .unwrap()
                .contents()
        );
        assert_eq!(
            pem::parse(pair.key.as_bytes()).unwrap().tag(),
            "PRIVATE KEY"
        );
    }
}
