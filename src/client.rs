use bytes::Bytes;
use h3_util::client::H3Connector;

#[derive(Clone)]
pub struct IrohH3Connector<A> {
    endpoint: iroh::Endpoint,
    addr: A,
}

impl<A: Clone + Into<iroh::EndpointAddr>> IrohH3Connector<A> {
    pub fn new(endpoint: iroh::Endpoint, addr: A) -> Self {
        Self { endpoint, addr }
    }
}

impl<A: Clone + Into<iroh::EndpointAddr> + Send + Sync + 'static> H3Connector for IrohH3Connector<A> {
    type CONN = iroh_h3::Connection;
    type OS = iroh_h3::OpenStreams;
    type SS = iroh_h3::SendStream<Bytes>;
    type RS = iroh_h3::RecvStream;
    type BS = iroh_h3::BidiStream<Bytes>;

    async fn connect(&self) -> Result<Self::CONN, h3_util::Error> {
        let addr: iroh::EndpointAddr = self.addr.clone().into();
        let conn = self
            .endpoint
            .connect(addr, b"h3")
            .await
            .map_err(|e| Box::new(e) as h3_util::Error)?;
        Ok(iroh_h3::Connection::new(conn))
    }
}
