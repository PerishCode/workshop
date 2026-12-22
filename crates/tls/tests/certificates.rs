use std::{fs, os::unix::fs::PermissionsExt};
use time::Duration;
use workshop_tls::*;
use x509_parser::parse_x509_certificate;
fn bytes(path: &std::path::Path) -> Vec<u8> {
    rustls_pemfile::certs(&mut fs::read(path).unwrap().as_slice())
        .next()
        .unwrap()
        .unwrap()
        .to_vec()
}
#[test]
fn lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let p = CertPaths::new(dir.path());
    let mut c = CaConfig::default();
    assert!(ensure_ca(&p).unwrap());
    let root = bytes(&p.ca_cert);
    let cert = parse_x509_certificate(&root).unwrap().1;
    assert!(cert.is_ca());
    assert_eq!(cert.subject(), cert.issuer());
    assert_eq!(cert.public_key().subject_public_key.data.len(), 65);
    assert!(!ensure_ca(&p).unwrap());
    assert!(ensure_leaf(&p, &c).unwrap());
    for (path, mode) in [
        (&p.ca_key, 0o600),
        (&p.ca_cert, 0o644),
        (&p.leaf_key, 0o600),
        (&p.leaf_cert, 0o644),
    ] {
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, mode);
    }
    let leaf = bytes(&p.leaf_cert);
    let parsed = parse_x509_certificate(&leaf).unwrap().1;
    assert_eq!(parsed.issuer(), cert.subject());
    assert_eq!(
        parsed
            .subject_alternative_name()
            .unwrap()
            .unwrap()
            .value
            .general_names
            .len(),
        5
    );
    let end = parsed.validity().not_after.to_datetime();
    assert!(!needs_renewal(&leaf, &c, end - Duration::days(14)).unwrap());
    assert!(needs_renewal(&leaf, &c, end - Duration::days(13)).unwrap());
    assert!(!ensure_leaf(&p, &c).unwrap());
    build_server_config(&p).unwrap();
    c.host = "other.test".into();
    assert!(needs_renewal(&leaf, &c, time::OffsetDateTime::now_utc()).unwrap());
    assert!(ensure_leaf(&p, &c).unwrap());
    assert_ne!(leaf, bytes(&p.leaf_cert));
    assert_eq!(root, bytes(&p.ca_cert));
    fs::write(&p.leaf_key, "bad").unwrap();
    assert!(ensure_leaf(&p, &c).unwrap());
    assert!(!ensure_leaf(&p, &c).unwrap());
    fs::remove_file(&p.ca_key).unwrap();
    assert!(ensure_ca(&p).is_err());
    assert_eq!(bytes(&p.ca_cert), root);
}
