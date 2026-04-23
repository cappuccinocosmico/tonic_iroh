use bytes::Bytes;
use h3_util::client::H3Connector;

#[derive(Clone)]
pub struct IrohH3Connector {
    endpoint: iroh::Endpoint,
    addr: iroh::EndpointAddr,
}

impl IrohH3Connector {
    pub fn new(endpoint: iroh::Endpoint, addr: iroh::EndpointAddr) -> Self {
        Self { endpoint, addr }
    }
}

impl H3Connector for IrohH3Connector {
    type CONN = iroh_h3::Connection;
    type OS = iroh_h3::OpenStreams;
    type SS = iroh_h3::SendStream<Bytes>;
    type RS = iroh_h3::RecvStream;
    type BS = iroh_h3::BidiStream<Bytes>;

    async fn connect(&self) -> Result<Self::CONN, h3_util::Error> {
        let conn = self
            .endpoint
            .connect(self.addr.clone(), b"h3")
            .await
            .map_err(|e| Box::new(e) as h3_util::Error)?;
        Ok(iroh_h3::Connection::new(conn))
    }
}
