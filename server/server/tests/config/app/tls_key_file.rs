use bvc_server_lib::config::TlsKeyFile;
use rustls_pemfile::Item;

#[test]
fn a_key_file_with_ec_parameters_yields_only_the_key() {
    let key = rcgen::KeyPair::generate().expect("key pair");
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("server.key");
    let file = format!(
        "-----BEGIN EC PARAMETERS-----\nBggqhkjOPQMBBw==\n-----END EC PARAMETERS-----\n{}",
        key.serialize_pem()
    );
    std::fs::write(&path, file).expect("write key file");

    let pem = TlsKeyFile::single_key_pem(&path).expect("a key");

    let mut reader = std::io::BufReader::new(pem.as_bytes());
    let items: Vec<Item> = rustls_pemfile::read_all(&mut reader)
        .collect::<Result<_, _>>()
        .expect("valid pem");
    assert_eq!(items.len(), 1);
    match &items[0] {
        Item::Pkcs8Key(k) => assert_eq!(k.secret_pkcs8_der(), key.serialize_der().as_slice()),
        other => panic!("expected a PKCS#8 key, got {other:?}"),
    }
}

#[test]
fn a_file_without_a_key_is_refused_with_its_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("empty.key");
    std::fs::write(
        &path,
        "-----BEGIN EC PARAMETERS-----\nBggqhkjOPQMBBw==\n-----END EC PARAMETERS-----\n",
    )
    .expect("write key file");

    let err = TlsKeyFile::single_key_pem(&path).expect_err("no key in the file");

    assert!(
        err.to_string().contains(&path.display().to_string()),
        "error should name the path, got: {err}"
    );
}
