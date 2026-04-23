//! tonic-iroh: gRPC over HTTP/3 for tonic using iroh QUIC transport.

pub mod client;
pub mod endpoint;
mod acceptor;
mod server;

pub use acceptor::H3IrohAcceptor;
pub use client::IrohH3Connector;
pub use server::IrohH3Server;
