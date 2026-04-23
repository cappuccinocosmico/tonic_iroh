//! Convenience helpers for creating iroh [`Endpoint`]s pre-configured for HTTP/3 (gRPC).

pub use iroh::{Endpoint, EndpointAddr, EndpointId};
pub use iroh::endpoint::presets;

/// Create a new [`iroh::Endpoint::Builder`] with the HTTP/3 ALPN (`b"h3"`) pre-configured.
///
/// The preset determines the network configuration (relay, discovery, etc.).
/// For DHT-based discovery, use [`presets::N0`].
///
/// # Example
///
/// ```no_run
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let endpoint = tonic_iroh::endpoint::builder(tonic_iroh::endpoint::presets::N0)
///     .bind()
///     .await?;
/// # Ok(())
/// # }
/// ```
pub fn builder(preset: impl iroh::endpoint::presets::Preset) -> iroh::endpoint::Builder {
    iroh::Endpoint::builder(preset)
        .alpns(vec![b"h3".to_vec()])
}
