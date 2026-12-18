//! Shared HTTPS configuration for desktop services.

pub fn system_tls() -> ureq::tls::TlsConfig {
    // Use the computer's trusted certificates, including those for trusted proxies.
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
        .build()
}
