//! tonic-iroh: gRPC over HTTP/3 for tonic using iroh QUIC transport.

mod acceptor;
mod server;

pub use acceptor::H3IrohAcceptor;
pub use server::IrohH3Server;
