use ::time::{Duration, OffsetDateTime};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
    KeyUsagePurpose, PKCS_ECDSA_P256_SHA256,
};
use rustls::{
    RootCertStore, ServerConfig,
    pki_types::{CertificateDer, UnixTime},
};
use std::{
    fs::{self, File, Permissions},
    io::{self, Write},
    net::Ipv4Addr,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use x509_parser::prelude::*;
#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Debug, Clone)]
pub struct CertPaths {
    pub ca_cert: PathBuf,
    pub ca_key: PathBuf,
    pub leaf_cert: PathBuf,
    pub leaf_key: PathBuf,
}
impl CertPaths {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        let d = dir.as_ref();
        Self {
            ca_cert: d.join("ca.pem"),
            ca_key: d.join("ca.key"),
            leaf_cert: d.join("leaf.pem"),
            leaf_key: d.join("leaf.key"),
        }
    }
}
#[derive(Debug, Clone)]
pub struct CaConfig {
    pub host: String,
    pub ip: Ipv4Addr,
    pub port: u16,
}
impl Default for CaConfig {
    fn default() -> Self {
        Self {
            host: "workshop.perish".into(),
            ip: Ipv4Addr::new(127, 0, 0, 42),
            port: 9443,
        }
    }
}
impl CaConfig {
    fn names(&self) -> Vec<String> {
        let mut names = vec![
            self.host.clone(),
            "workshop.localhost".into(),
            self.ip.to_string(),
            "127.0.0.1".into(),
            "::1".into(),
        ];
        names.sort();
        names.dedup();
        names
    }
}
fn write(path: &Path, pem: &str, mode: u32) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(&tmp)?;
    file.set_permissions(Permissions::from_mode(mode))?;
    file.write_all(pem.as_bytes())?;
    file.sync_all()?;
    fs::rename(tmp, path)
}
fn lock(paths: &CertPaths) -> Result<File> {
    let dir = paths.ca_cert.parent().ok_or("missing directory")?;
    fs::create_dir_all(dir)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.join("cert.lock"))?;
    file.lock()?;
    Ok(file)
}
fn der(path: &Path) -> Result<CertificateDer<'static>> {
    Ok(
        rustls_pemfile::certs(&mut io::BufReader::new(File::open(path)?))
            .next()
            .ok_or("missing certificate")??,
    )
}
fn parse(bytes: &[u8]) -> Result<X509Certificate<'_>> {
    Ok(parse_x509_certificate(bytes)
        .map_err(|_| "invalid certificate")?
        .1)
}
fn root(p: &CertPaths) -> Result<bool> {
    if p.ca_cert.try_exists()? || p.ca_key.try_exists()? {
        let bytes = der(&p.ca_cert)?;
        let cert = parse(&bytes)?;
        fs::set_permissions(&p.ca_key, Permissions::from_mode(0o600))?;
        fs::set_permissions(&p.ca_cert, Permissions::from_mode(0o644))?;
        let key = KeyPair::from_pem(&fs::read_to_string(&p.ca_key)?)?;
        if !cert.is_ca()
            || !cert.validity().is_valid()
            || cert.public_key().raw != key.public_key_der()
        {
            return Err("invalid workshop root or key mismatch".into());
        }
        return Ok(false);
    }
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
    let mut params = CertificateParams::default();
    params
        .distinguished_name
        .push(DnType::CommonName, "Workshop Local Root");
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    params.not_before = OffsetDateTime::now_utc() - Duration::minutes(5);
    params.not_after = OffsetDateTime::now_utc() + Duration::days(3650);
    let cert = params.self_signed(&key)?;
    write(&p.ca_key, &key.serialize_pem(), 0o600)?;
    write(&p.ca_cert, &cert.pem(), 0o644)?;
    Ok(true)
}
pub fn ensure_ca(p: &CertPaths) -> Result<bool> {
    let _guard = lock(p)?;
    root(p)
}
pub fn needs_renewal(bytes: &[u8], config: &CaConfig, now: OffsetDateTime) -> Result<bool> {
    let cert = parse(bytes)?;
    let validity = cert.validity();
    if validity.not_before.timestamp() > now.unix_timestamp()
        || validity.not_after.timestamp() < (now + Duration::days(14)).unix_timestamp()
    {
        return Ok(true);
    }
    let Some(san) = cert.subject_alternative_name()? else {
        return Ok(true);
    };
    let mut names = Vec::new();
    for name in &san.value.general_names {
        names.push(match name {
            GeneralName::DNSName(n) => n.to_string(),
            GeneralName::IPAddress(ip) if ip.len() == 4 => {
                Ipv4Addr::from(<[u8; 4]>::try_from(*ip)?).to_string()
            }
            GeneralName::IPAddress(ip) => {
                std::net::Ipv6Addr::from(<[u8; 16]>::try_from(*ip)?).to_string()
            }
            _ => return Ok(true),
        })
    }
    names.sort();
    Ok(names != config.names())
}
fn reusable(p: &CertPaths, c: &CaConfig) -> Result<bool> {
    let leaf = der(&p.leaf_cert)?;
    if needs_renewal(&leaf, c, OffsetDateTime::now_utc())? {
        return Ok(false);
    }
    let mut roots = RootCertStore::empty();
    roots.add(der(&p.ca_cert)?)?;
    rustls::client::verify_server_cert_signed_by_trust_anchor(
        &rustls::server::ParsedCertificate::try_from(&leaf)?,
        &roots,
        &[],
        UnixTime::now(),
        provider().signature_verification_algorithms.all,
    )?;
    build_server_config(p)?;
    Ok(true)
}
pub fn ensure_leaf(p: &CertPaths, c: &CaConfig) -> Result<bool> {
    let _guard = lock(p)?;
    root(p)?;
    if reusable(p, c).unwrap_or(false) {
        fs::set_permissions(&p.leaf_key, Permissions::from_mode(0o600))?;
        return Ok(false);
    }
    let signer = KeyPair::from_pem(&fs::read_to_string(&p.ca_key)?)?;
    let ca = CertificateParams::from_ca_cert_der(&der(&p.ca_cert)?)?.self_signed(&signer)?;
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
    let mut params = CertificateParams::new(c.names())?;
    params
        .distinguished_name
        .push(DnType::CommonName, c.host.clone());
    params.not_before = OffsetDateTime::now_utc() - Duration::minutes(5);
    params.not_after = OffsetDateTime::now_utc() + Duration::days(90);
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let cert = params.signed_by(&key, &ca, &signer)?;
    write(&p.leaf_key, &key.serialize_pem(), 0o600)?;
    write(&p.leaf_cert, &cert.pem(), 0o644)?;
    Ok(true)
}
pub fn build_server_config(p: &CertPaths) -> Result<ServerConfig> {
    let key = rustls_pemfile::private_key(&mut io::BufReader::new(File::open(&p.leaf_key)?))?
        .ok_or("missing private key")?;
    Ok(ServerConfig::builder_with_provider(provider().into())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![der(&p.leaf_cert)?], key)?)
}
