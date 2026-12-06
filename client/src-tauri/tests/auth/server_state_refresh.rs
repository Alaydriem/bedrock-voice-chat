use bvc_client_lib::{CredentialStore, ServerStateRefresh};
use common::response::auth::AuthStateResponse;
use common::structs::permission::ServerPermissions;

fn response(ca: Option<&str>) -> AuthStateResponse {
    AuthStateResponse {
        server_permissions: ServerPermissions::default(),
        certificate: None,
        certificate_key: None,
        certificate_ca: ca.map(str::to_string),
    }
}

#[test]
fn a_new_root_is_written_when_the_stored_one_differs() {
    let writes = ServerStateRefresh::plan(Some("old"), &response(Some("new")));
    assert_eq!(writes.certificate_ca.as_deref(), Some("new"));
}

#[test]
fn an_equal_root_is_not_written_again() {
    let writes = ServerStateRefresh::plan(Some("same"), &response(Some("same")));
    assert_eq!(writes.certificate_ca, None);
}

#[test]
fn no_root_in_the_response_writes_nothing() {
    let writes = ServerStateRefresh::plan(Some("stored"), &response(None));
    assert_eq!(writes.certificate_ca, None);
    assert!(!writes.needs_api_rebuild());
}

#[test]
fn a_root_that_failed_to_write_is_planned_again_on_the_next_call() {
    let resp = response(Some("new"));
    let first = ServerStateRefresh::plan(Some("old"), &resp);
    let second = ServerStateRefresh::plan(Some("old"), &resp);
    assert_eq!(first.certificate_ca.as_deref(), Some("new"));
    assert_eq!(second.certificate_ca.as_deref(), Some("new"));
}

#[test]
fn a_new_root_alone_requires_an_api_client_rebuild() {
    let writes = ServerStateRefresh::plan(None, &response(Some("new")));
    assert!(writes.certificate.is_none());
    assert!(writes.needs_api_rebuild());
}

struct FakeStore {
    values: std::collections::HashMap<String, String>,
    failing: Vec<(String, String)>,
}

impl FakeStore {
    fn new(entries: &[(&str, &str)], failing: &[&str]) -> Self {
        Self {
            values: entries
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            failing: failing
                .iter()
                .map(|k| (k.to_string(), "write failed".to_string()))
                .collect(),
        }
    }
}

impl CredentialStore for FakeStore {
    fn get_credential(&mut self, _server: &str, key: &str) -> Result<String, anyhow::Error> {
        self.values
            .get(key)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing"))
    }

    fn set_credential(
        &mut self,
        _server: &str,
        key: &str,
        value: &str,
    ) -> Result<(), anyhow::Error> {
        if let Some((_, message)) = self.failing.iter().find(|(k, _)| k == key) {
            return Err(anyhow::anyhow!(message.clone()));
        }
        self.values.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn set_certificate_pair(
        &mut self,
        _server: &str,
        certificate: &str,
        certificate_key: &str,
    ) -> Result<(), anyhow::Error> {
        if let Some((_, message)) = self
            .failing
            .iter()
            .find(|(k, _)| k == "certificate" || k == "certificate_key")
        {
            return Err(anyhow::anyhow!(message.clone()));
        }
        self.values
            .insert("certificate".to_string(), certificate.to_string());
        self.values
            .insert("certificate_key".to_string(), certificate_key.to_string());
        Ok(())
    }
}

fn pair_response(cert: &str, key: &str, ca: Option<&str>) -> AuthStateResponse {
    let mut resp = response(ca);
    resp.certificate = Some(cert.to_string());
    resp.certificate_key = Some(key.to_string());
    resp
}

const OLD: [(&str, &str); 3] = [
    ("certificate", "old-cert"),
    ("certificate_key", "old-key"),
    ("certificate_ca", "old-ca"),
];

#[test]
fn a_failed_certificate_write_keeps_the_old_pair_and_rebuilds_from_it() {
    let mut store = FakeStore::new(&OLD, &["certificate"]);
    let resp = pair_response("new-cert", "new-key", Some("new-ca"));

    let rebuild = ServerStateRefresh::apply(&mut store, "s", &resp);

    assert_eq!(store.values["certificate"], "old-cert");
    assert_eq!(store.values["certificate_key"], "old-key");
    assert_eq!(
        rebuild,
        Some(("new-ca".to_string(), "old-certold-key".to_string()))
    );
}

#[test]
fn a_failed_key_write_keeps_the_old_pair() {
    let mut store = FakeStore::new(&OLD, &["certificate_key"]);
    let resp = pair_response("new-cert", "new-key", None);

    let rebuild = ServerStateRefresh::apply(&mut store, "s", &resp);

    assert_eq!(store.values["certificate"], "old-cert");
    assert_eq!(store.values["certificate_key"], "old-key");
    assert_eq!(
        rebuild,
        Some(("old-ca".to_string(), "old-certold-key".to_string()))
    );
}

#[test]
fn a_stored_pair_is_replaced_and_used_when_both_writes_succeed() {
    let mut store = FakeStore::new(&OLD, &[]);
    let resp = pair_response("new-cert", "new-key", None);

    let rebuild = ServerStateRefresh::apply(&mut store, "s", &resp);

    assert_eq!(store.values["certificate"], "new-cert");
    assert_eq!(store.values["certificate_key"], "new-key");
    assert_eq!(
        rebuild,
        Some(("old-ca".to_string(), "new-certnew-key".to_string()))
    );
}
