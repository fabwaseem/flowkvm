use super::*;

#[test]
fn pairing_codes_are_well_formed_and_normalize() {
    for _ in 0..100 {
        let c = generate_pairing_code();
        assert_eq!(c.len(), 9);
        assert_eq!(&c[4..5], "-");
        let n = normalize_pairing_code(&c).unwrap();
        assert_eq!(n.len(), 8);
    }
    assert_eq!(
        normalize_pairing_code("abcd-ef0o").as_deref(),
        Some("ABCDEF00")
    );
    assert_eq!(
        normalize_pairing_code("il12 3456").as_deref(),
        Some("11123456")
    );
    assert!(normalize_pairing_code("ABCD-EFG").is_none());
    assert!(normalize_pairing_code("ABCD-EFGU").is_none()); // U is not Crockford
}

#[test]
fn successful_pairing_produces_same_key() {
    let fp_h = [1u8; 32];
    let fp_c = [2u8; 32];
    let code = "7K3MQ9XZ";
    let (client, req) = PairingClient::start(code);
    let (pending, reply, confirm_h) =
        PairingHostPending::respond(code, &req, &fp_h, &fp_c).unwrap();
    let (k_client, confirm_c) = client.finish(&reply, &confirm_h, &fp_h, &fp_c).unwrap();
    let k_host = pending.verify(&confirm_c).unwrap();
    assert_eq!(k_client, k_host);
}

#[test]
fn wrong_code_fails_on_both_sides() {
    let fp_h = [1u8; 32];
    let fp_c = [2u8; 32];
    let (client, req) = PairingClient::start("AAAAAAAA");
    let (_pending, reply, confirm_h) =
        PairingHostPending::respond("AAAAAAAB", &req, &fp_h, &fp_c).unwrap();
    assert!(client.finish(&reply, &confirm_h, &fp_h, &fp_c).is_err());
}

#[test]
fn mitm_with_different_fingerprints_fails_even_with_right_code() {
    // The MITM knows nothing about the code, but even if it relays SPAKE messages, each side
    // sees different certificate fingerprints, so key confirmation fails.
    let code = "7K3MQ9XZ";
    let (client, req) = PairingClient::start(code);
    // host sees the attacker's cert as "client"
    let (_pending, reply, confirm_h) =
        PairingHostPending::respond(code, &req, &[1; 32], &[0xEE; 32]).unwrap();
    // client sees the attacker's cert as "host"
    assert!(client
        .finish(&reply, &confirm_h, &[0xDD; 32], &[2; 32])
        .is_err());
}

#[test]
fn auth_mac_binds_every_field() {
    let key = [7u8; 32];
    let nh = [1u8; 32];
    let nc = [2u8; 32];
    let fh = [3u8; 32];
    let fc = [4u8; 32];
    let t = AuthTranscript {
        nonce_h: &nh,
        nonce_c: &nc,
        fp_h: &fh,
        fp_c: &fc,
        session_id: 99,
    };
    let tag = auth_mac(&key, AuthRole::Host, &t);
    assert!(verify_auth_mac(&key, AuthRole::Host, &t, &tag).is_ok());
    assert!(verify_auth_mac(&key, AuthRole::Client, &t, &tag).is_err());
    let t2 = AuthTranscript {
        session_id: 100,
        ..t
    };
    assert!(verify_auth_mac(&key, AuthRole::Host, &t2, &tag).is_err());
    let other_nonce = [9u8; 32];
    let t3 = AuthTranscript {
        nonce_c: &other_nonce,
        ..t
    };
    assert!(verify_auth_mac(&key, AuthRole::Host, &t3, &tag).is_err());
    assert!(verify_auth_mac(&[8u8; 32], AuthRole::Host, &t, &tag).is_err());
}

#[test]
fn identity_and_tls_configs_build() {
    let id = DeviceIdentity::generate().unwrap();
    assert_eq!(id.fingerprint, fingerprint(&id.cert_der));
    server_config(&id).unwrap();
    client_config(&id).unwrap();
    let id2 = DeviceIdentity::generate().unwrap();
    assert_ne!(id.fingerprint, id2.fingerprint);
}

#[test]
fn hex_roundtrip_and_session_ids() {
    let b = random_bytes::<16>();
    assert_eq!(unhex::<16>(&hex(&b)), Some(b));
    assert!(unhex::<16>("zz").is_none());
    for _ in 0..1000 {
        assert_ne!(random_session_id(), 0);
    }
}

#[test]
fn secret_store_roundtrip() {
    let dir = std::env::temp_dir().join(format!("flowkvm-secret-{}", std::process::id()));
    let store = secret_store::SecretStore::open(&dir).unwrap();
    let secret = b"super secret pairing key material";
    let blob = store.protect(secret).unwrap();
    // DPAPI on Windows, ChaCha20-Poly1305 with a 0600 key file elsewhere: never in clear.
    assert!(
        !blob.windows(secret.len()).any(|w| w == secret),
        "must not be stored in clear"
    );
    assert_eq!(store.unprotect(&blob).unwrap(), secret);
    assert!(store.unprotect(b"garbage").is_err());
}

#[test]
fn derived_codes_and_security_numbers_are_stable_and_symmetric() {
    let (a, b) = ([1u8; 32], [2u8; 32]);
    let c = derive_pairing_code(7, &a, &b);
    assert_eq!(normalize_pairing_code(&c).as_deref(), Some(c.as_str()));
    assert_eq!(c, derive_pairing_code(7, &a, &b));
    assert_ne!(c, derive_pairing_code(8, &a, &b));
    assert_ne!(c, derive_pairing_code(7, &b, &a));
    assert_eq!(security_number(&a, &b), security_number(&b, &a));
    assert_ne!(security_number(&a, &b), security_number(&a, &[3u8; 32]));
    assert_eq!(security_number(&a, &b).len(), 7);
}

/// Two data folders have two keys, and opening one never disturbs the other (the old design
/// kept one key per process, so parallel stores swapped keys).
#[cfg(not(windows))]
#[test]
fn secret_stores_are_independent() {
    let base = std::env::temp_dir().join(format!("flowkvm-secret-pair-{}", std::process::id()));
    let a = secret_store::SecretStore::open(&base.join("a")).unwrap();
    let blob = a.protect(b"for a only").unwrap();
    let b = secret_store::SecretStore::open(&base.join("b")).unwrap();
    assert_eq!(a.unprotect(&blob).unwrap(), b"for a only");
    assert!(b.unprotect(&blob).is_err());
    let a2 = secret_store::SecretStore::open(&base.join("a")).unwrap();
    assert_eq!(a2.unprotect(&blob).unwrap(), b"for a only");
    let _ = std::fs::remove_dir_all(&base);
}
