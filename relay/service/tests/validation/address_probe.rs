use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{StatusCode, header};
use axum::routing::get;
use axum_server::tls_rustls::RustlsConfig;
use bvc_relay_service::validation::{LiveAddressProbe, ProbeOutcome};
use time::Duration as Validity;
use tokio::net::TcpListener;

use crate::harness::CertificateFixture;

const NAME: &str = "preflight.test";
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

struct ProbeFixture;

impl ProbeFixture {
    fn probe() -> LiveAddressProbe {
        bvc_relay_service::runtime::TlsProvider::install();
        LiveAddressProbe::reachability(Duration::from_secs(3), Duration::from_secs(3))
    }

    // A TLS responder on an ephemeral loopback port that answers every nonce request with
    // `body`.
    async fn responder(body: &'static str) -> SocketAddr {
        Self::serve(Router::new().route(
            "/health/enrollment-nonce",
            get(move || async move { body }),
        ))
        .await
    }

    async fn serve(app: Router) -> SocketAddr {
        let fixture = CertificateFixture::issue(NAME, Validity::days(1));
        let config = RustlsConfig::from_pem(
            fixture.material.chain_pem.into_bytes(),
            fixture.material.key_pem.into_bytes(),
        )
        .await
        .expect("a TLS config");
        let listener = std::net::TcpListener::bind((LOOPBACK, 0)).expect("a loopback listener");
        let addr = listener.local_addr().expect("a bound address");
        tokio::spawn(async move {
            axum_server::from_tcp_rustls(listener, config)
                .serve(app.into_make_service())
                .await
        });
        addr
    }
}

// The server being checked is a BVC server, which speaks TLS 1.3 only. A probe that
// settled for TLS 1.2 would call something else an answer.
#[tokio::test]
async fn a_server_that_offers_only_tls12_is_not_answered() {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use rustls::version::TLS12;

    let fixture = CertificateFixture::issue(NAME, Validity::days(1));
    let chain = CertificateDer::pem_slice_iter(fixture.material.chain_pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .expect("a chain");
    let key = PrivateKeyDer::from_pem_slice(fixture.material.key_pem.as_bytes()).expect("a key");
    let config = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_protocol_versions(&[&TLS12])
    .expect("server versions")
    .with_no_client_auth()
    .with_single_cert(chain, key)
    .expect("a TLS 1.2 server config");

    let listener = std::net::TcpListener::bind((LOOPBACK, 0)).expect("a loopback listener");
    let addr = listener.local_addr().expect("a bound address");
    let app = Router::new().route("/health/enrollment-nonce", get(|| async { "expected" }));
    tokio::spawn(async move {
        axum_server::from_tcp_rustls(
            listener,
            RustlsConfig::from_config(std::sync::Arc::new(config)),
        )
        .serve(app.into_make_service())
        .await
    });

    let outcome = ProbeFixture::probe().probe(NAME, LOOPBACK, addr.port(), "expected").await;

    assert_ne!(outcome, ProbeOutcome::Answered);
}

#[tokio::test]
async fn a_redirect_is_wrong_service_and_is_not_followed() {
    let target = TcpListener::bind((LOOPBACK, 0)).await.unwrap();
    let location = format!("https://{}/", target.local_addr().unwrap());
    let addr = ProbeFixture::serve(Router::new().route(
        "/health/enrollment-nonce",
        get(move || async move { (StatusCode::FOUND, [(header::LOCATION, location)]) }),
    ))
    .await;

    let outcome = ProbeFixture::probe().probe(NAME, LOOPBACK, addr.port(), "expected").await;

    assert_eq!(outcome, ProbeOutcome::WrongService);
    let connected = tokio::time::timeout(Duration::from_millis(500), target.accept()).await;
    assert!(connected.is_err(), "the redirect target was dialled");
}

#[tokio::test]
async fn a_body_larger_than_a_nonce_is_wrong_service_even_around_the_right_nonce() {
    let body = format!("expected{}", " ".repeat(4096));
    let addr = ProbeFixture::serve(Router::new().route(
        "/health/enrollment-nonce",
        get(move || {
            let body = body.clone();
            async move { body }
        }),
    ))
    .await;

    assert_eq!(
        ProbeFixture::probe().probe(NAME, LOOPBACK, addr.port(), "expected").await,
        ProbeOutcome::WrongService
    );
}

#[tokio::test]
async fn a_chunked_body_larger_than_a_nonce_is_wrong_service() {
    let addr = ProbeFixture::serve(Router::new().route(
        "/health/enrollment-nonce",
        get(|| async {
            let chunks = (0..64).map(|_| Ok::<_, std::convert::Infallible>(vec![b' '; 64]));
            let mut padded = vec![Ok(b"expected".to_vec())];
            padded.extend(chunks);
            Body::from_stream(futures_util::stream::iter(padded))
        }),
    ))
    .await;

    assert_eq!(
        ProbeFixture::probe().probe(NAME, LOOPBACK, addr.port(), "expected").await,
        ProbeOutcome::WrongService
    );
}

#[tokio::test]
async fn a_closed_port_is_refused() {
    let listener = TcpListener::bind((LOOPBACK, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    assert_eq!(ProbeFixture::probe().probe(NAME, LOOPBACK, port, "n").await, ProbeOutcome::Refused);
}

#[tokio::test]
async fn a_listener_that_never_answers_times_out() {
    let listener = TcpListener::bind((LOOPBACK, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let held = tokio::spawn(async move {
        let mut sockets = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            sockets.push(socket);
        }
    });

    let probe = LiveAddressProbe::reachability(Duration::from_secs(1), Duration::from_secs(1));
    assert_eq!(probe.probe(NAME, LOOPBACK, port, "n").await, ProbeOutcome::TimedOut);
    held.abort();
}

#[tokio::test]
async fn the_wrong_nonce_is_wrong_service() {
    let addr = ProbeFixture::responder("other").await;

    assert_eq!(
        ProbeFixture::probe().probe(NAME, LOOPBACK, addr.port(), "expected").await,
        ProbeOutcome::WrongService
    );
}

#[tokio::test]
async fn a_reachability_probe_reads_the_nonce_behind_an_ml_dsa_87_certificate() {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_87).expect("an ML-DSA-87 key");
    let certificate = rcgen::CertificateParams::new(vec![NAME.to_string()])
        .expect("certificate params")
        .self_signed(&key)
        .expect("a self-signed ML-DSA-87 certificate");
    let config = RustlsConfig::from_pem(
        certificate.pem().into_bytes(),
        key.serialize_pem().into_bytes(),
    )
    .await
    .expect("a TLS config");

    let listener = std::net::TcpListener::bind((LOOPBACK, 0)).expect("a loopback listener");
    let addr = listener.local_addr().expect("a bound address");
    let app = Router::new().route("/health/enrollment-nonce", get(|| async { "expected" }));
    tokio::spawn(async move {
        axum_server::from_tcp_rustls(listener, config)
            .serve(app.into_make_service())
            .await
    });

    assert_eq!(
        ProbeFixture::probe().probe(NAME, LOOPBACK, addr.port(), "expected").await,
        ProbeOutcome::Answered
    );
}

#[tokio::test]
async fn the_right_nonce_is_answered() {
    let addr = ProbeFixture::responder("expected").await;

    assert_eq!(
        ProbeFixture::probe().probe(NAME, LOOPBACK, addr.port(), "expected").await,
        ProbeOutcome::Answered
    );
}
