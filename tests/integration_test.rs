use std::time::Duration;

use tonic::{Request, Response, Status};

pub mod echo {
    tonic::include_proto!("echo");
}

#[derive(Default, Clone)]
pub struct EchoService;

#[tonic::async_trait]
impl echo::echo_server::Echo for EchoService {
    async fn say_hello(
        &self,
        request: Request<echo::HelloRequest>,
    ) -> Result<Response<echo::HelloResponse>, Status> {
        let name = request.into_inner().name;
        let reply = echo::HelloResponse {
            message: format!("Hello, {}!", name),
        };
        Ok(Response::new(reply))
    }
}

#[tokio::test]
async fn test_echo() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // 1. Create server endpoint with ALPN b"h3"
    let server_ep = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
        .alpns(vec![b"h3".to_vec()])
        .bind()
        .await?;

    let server_addr = server_ep.addr();

    // 2. Build tonic EchoServer and serve via IrohH3Server
    let svc = echo::echo_server::EchoServer::new(EchoService);
    let routes = tonic::service::Routes::new(svc);

    let server = tonic_iroh::IrohH3Server::new(server_ep.clone());
    tokio::spawn(async move {
        if let Err(e) = server.serve(routes).await {
            eprintln!("server error: {}", e);
        }
    });

    // Give the server a moment to start accepting
    tokio::time::sleep(Duration::from_millis(500)).await;

    // 3. Create client endpoint
    let client_ep = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
        .bind()
        .await?;

    // 4. Build connector and channel
    let connector = tonic_iroh::client::IrohH3Connector::new(client_ep, server_addr);
    let uri = http::Uri::builder()
        .scheme("https")
        .authority("localhost")
        .path_and_query("/")
        .build()?;

    let channel = tonic_h3::H3Channel::new(connector, uri);
    let mut client = echo::echo_client::EchoClient::new(channel);

    // 5. Call SayHello with a generous timeout
    let request = Request::new(echo::HelloRequest {
        name: "World".to_string(),
    });

    let response = tokio::time::timeout(Duration::from_secs(30), client.say_hello(request))
        .await
        .map_err(|_| "RPC timed out")??;

    assert_eq!(response.into_inner().message, "Hello, World!");

    // Clean up
    server_ep.close().await;

    Ok(())
}
