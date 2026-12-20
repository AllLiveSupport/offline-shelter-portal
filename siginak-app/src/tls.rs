use std::{fs, path::Path};
use rcgen::{BasicConstraints, CertificateParams, DistinguishedName, DnType, IsCa, KeyPair, SanType};

fn write_private_key(path: &Path, pem: &str) -> Result<(), String> {
    if fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
        let _ = fs::remove_file(path);
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| e.to_string())?;
        f.write_all(pem.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(not(unix))]
    fs::write(path, pem).map_err(|e| e.to_string())
}

pub fn ensure_local_tls(cert_dir: &Path, lan_ip: &str) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>), String> {
    fs::create_dir_all(cert_dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(cert_dir, fs::Permissions::from_mode(0o700));
    }
    let ca_crt_p = cert_dir.join("siginak-root-ca.crt");
    let ca_key_p = cert_dir.join("siginak-root-ca.key");
    let ca_ser_p = cert_dir.join("siginak-root-ca.serial");

    let mut ca_params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "SIGINAK PORTAL Yerel Root CA");
    dn.push(DnType::OrganizationName, "Offline Survival Hub");
    ca_params.distinguished_name = dn;
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);

    let (ca_pem_str, ca_cert, ca_key) = if ca_crt_p.is_file() && ca_key_p.is_file() {
        let existing_crt = fs::read_to_string(&ca_crt_p).map_err(|e| e.to_string())?;
        let key_str = fs::read_to_string(&ca_key_p).map_err(|e| e.to_string())?;
        let kp = KeyPair::from_pem(&key_str).map_err(|e| e.to_string())?;
        if let Ok(ser_txt) = fs::read_to_string(&ca_ser_p) {
            if let Ok(serial) = ser_txt.trim().parse::<u64>() {
                ca_params.serial_number = Some(rcgen::SerialNumber::from(serial.max(1)));
            }
        }
        let cert = ca_params.self_signed(&kp).map_err(|e| e.to_string())?;
        (existing_crt, cert, kp)
    } else {
        let mut rnd = [0u8; 8];
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().secure_random.fill(&mut rnd);
        let serial = u64::from_le_bytes(rnd).max(1);
        ca_params.serial_number = Some(rcgen::SerialNumber::from(serial));
        let kp = KeyPair::generate().map_err(|e| e.to_string())?;
        let cert = ca_params.self_signed(&kp).map_err(|e| e.to_string())?;
        let pem = cert.pem();
        fs::write(&ca_crt_p, &pem).map_err(|e| e.to_string())?;
        let _ = fs::write(&ca_ser_p, serial.to_string());
        write_private_key(&ca_key_p, &kp.serialize_pem())?;
        (pem, cert, kp)
    };

    let mut sans = vec![
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "siginak.local".to_string(),
    ];
    if !lan_ip.is_empty() && !sans.contains(&lan_ip.to_string()) {
        sans.push(lan_ip.to_string());
    }
    let mut leaf_params = CertificateParams::new(sans).map_err(|e| e.to_string())?;
    let mut ldn = DistinguishedName::new();
    ldn.push(DnType::CommonName, "SIGINAK PORTAL LAN Server");
    leaf_params.distinguished_name = ldn;
    if let Ok(ip) = lan_ip.parse() {
        leaf_params.subject_alt_names.push(SanType::IpAddress(ip));
    }
    if let Ok(ip) = "127.0.0.1".parse() {
        leaf_params.subject_alt_names.push(SanType::IpAddress(ip));
    }
    let leaf_kp = KeyPair::generate().map_err(|e| e.to_string())?;
    let leaf_cert = leaf_params.signed_by(&leaf_kp, &ca_cert, &ca_key).map_err(|e| e.to_string())?;

    Ok((
        ca_pem_str.into_bytes(),
        leaf_cert.pem().into_bytes(),
        leaf_kp.serialize_pem().into_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::ensure_local_tls;
    use std::fs;

    #[test]
    fn ensure_local_tls_reuses_ca_and_secures_key_permissions() {
        let dir = std::env::temp_dir().join(format!("siginak_tls_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (ca1, leaf1, key1) = ensure_local_tls(&dir, "192.168.43.10").expect("first tls gen");
        assert!(String::from_utf8_lossy(&ca1).contains("BEGIN CERTIFICATE"));
        assert!(String::from_utf8_lossy(&leaf1).contains("BEGIN CERTIFICATE"));
        assert!(String::from_utf8_lossy(&key1).contains("PRIVATE KEY"));
        assert!(dir.join("siginak-root-ca.serial").is_file());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("siginak-root-ca.key")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Second call must reuse identical Root CA certificate
        let (ca2, _, _) = ensure_local_tls(&dir, "192.168.43.10").expect("second tls gen");
        assert_eq!(ca1, ca2);
        let _ = fs::remove_dir_all(&dir);
    }
}
