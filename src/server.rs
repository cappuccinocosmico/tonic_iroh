//! Server implementation for tonic over iroh.

pub type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct IrohH3Server {
    endpoint: iroh::Endpoint,
}

impl IrohH3Server {
    pub fn new(endpoint: iroh::Endpoint) -> Self {
        Self { endpoint }
    }

    pub async fn serve(self, routes: tonic::service::Routes) -> Result<(), Error> {
        let (acceptor, tx) = super::acceptor::H3IrohAcceptor::new();
        let endpoint = self.endpoint.clone();
        tokio::spawn(super::acceptor::H3IrohAcceptor::accept_loop(endpoint, tx));

        tonic_h3::server::H3Router::new(routes).serve(acceptor).await
    }
}
