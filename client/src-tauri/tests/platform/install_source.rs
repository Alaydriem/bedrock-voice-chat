use bvc_client_lib::platform::InstallSource;

#[test]
fn no_package_identity_is_a_direct_download() {
    assert_eq!(
        InstallSource::from_package_status(15700),
        Some(InstallSource::Nsis)
    );
}

#[test]
fn a_package_identity_is_a_store_install() {
    assert_eq!(InstallSource::from_package_status(0), Some(InstallSource::Msix));
    assert_eq!(
        InstallSource::from_package_status(122),
        Some(InstallSource::Msix)
    );
}

#[test]
fn an_unexpected_status_is_unknown() {
    assert_eq!(InstallSource::from_package_status(5), None);
}

#[cfg(windows)]
#[test]
fn the_test_process_has_no_package_identity() {
    assert_eq!(InstallSource::current(), Some(InstallSource::Nsis));
}
