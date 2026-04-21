//! Server implementation for tonic over iroh.

use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::{Buf, Bytes};
use h3::server::RequestStream;
use http_body::Body;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::BodyExt;
use hyper::{Request, Response};
use iroh_h3::RecvStream;
use tower::Service;

type BoxBody = UnsyncBoxBody<Bytes, tonic::Status>;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct IrohH3Server {
    endpoint: iroh::Endpoint,
}

impl IrohH3Server {
    pub fn new(endpoint: iroh::Endpoint) -> Self {
        Self { endpoint }
    }

    pub async fn serve<S>(self, svc: S) -> Result<(), Error>
    where
        S: Service<Request<BoxBody>, Response = Response<BoxBody>> + Clone + Send + 'static,
        S::Future: Send + 'static,
        S::Error: Into<Error> + Send + Sync,
    {
        let (acceptor, tx) = super::acceptor::H3IrohAcceptor::new();

        let endpoint = self.endpoint.clone();
        tokio::spawn(super::acceptor::H3IrohAcceptor::accept_loop(endpoint, tx));

        let mut acceptor = acceptor;
        loop {
            match (&mut acceptor).await {
                Ok(Some(conn)) => {
                    let svc = svc.clone();
                    tokio::spawn(async move {
                        if let Err(e) = serve_connection(conn, svc).await {
                            tracing::warn!("connection error: {}", e);
                        }
                    });
                }
                Ok(None) => break,
                Err(e) => {
                    tracing::warn!("accept error: {}", e);
                    break;
                }
            }
        }

        Ok(())
    }
}

async fn serve_connection<S>(conn: iroh_h3::Connection, svc: S) -> Result<(), Error>
where
    S: Service<Request<BoxBody>, Response = Response<BoxBody>> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Into<Error> + Send + Sync,
{
    let mut h3_conn = h3::server::Connection::new(conn).await?;

    loop {
        match h3_conn.accept().await {
            Ok(Some(resolver)) => {
                let svc = svc.clone();
                tokio::spawn(async move {
                    if let Err(e) = handle_request(resolver, svc).await {
                        tracing::warn!("request error: {}", e);
                    }
                });
            }
            Ok(None) => break,
            Err(e) => {
                tracing::warn!("h3 accept error: {}", e);
                break;
            }
        }
    }

    Ok(())
}

async fn handle_request<S>(
    resolver: h3::server::RequestResolver<iroh_h3::Connection, Bytes>,
    mut svc: S,
) -> Result<(), Error>
where
    S: Service<Request<BoxBody>, Response = Response<BoxBody>> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Into<Error> + Send + Sync,
{
    let (request, stream) = resolver.resolve_request().await?;
    let (parts, _) = request.into_parts();

    let (mut send, recv) = stream.split();
    let request_body = RequestBody { inner: recv };
    let request = Request::from_parts(parts, UnsyncBoxBody::new(request_body));

    let response = svc.call(request).await.map_err(|e| e.into())?;

    let (parts, body) = response.into_parts();
    let response_head: Response<()> = Response::from_parts(parts, ());
    send.send_response(response_head).await?;

    let mut body = body;
    while let Some(result) = body.frame().await {
        let frame = result.map_err(|e| Box::new(e) as Error)?;
        if let Some(data) = frame.data_ref() {
            send.send_data(data.clone()).await?;
        }
    }

    send.finish().await?;

    Ok(())
}

struct RequestBody {
    inner: RequestStream<RecvStream, Bytes>,
}

impl Body for RequestBody {
    type Data = Bytes;
    type Error = tonic::Status;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        let inner = self.get_mut();
        match inner.inner.poll_recv_data(cx) {
            Poll::Ready(Ok(Some(mut chunk))) => {
                let bytes = chunk.copy_to_bytes(chunk.remaining());
                Poll::Ready(Some(Ok(http_body::Frame::data(bytes))))
            }
            Poll::Ready(Ok(None)) => Poll::Ready(None),
            Poll::Ready(Err(e)) => {
                Poll::Ready(Some(Err(tonic::Status::internal(e.to_string()))))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}
