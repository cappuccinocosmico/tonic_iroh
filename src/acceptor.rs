//! H3Acceptor implementation for iroh connections.

use std::future::Future;
use std::pin::Pin;
use std::task::Poll;

use bytes::Bytes;
use iroh_h3::Connection as IrohH3Connection;
use tokio::sync::mpsc;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct H3IrohAcceptor {
    receiver: mpsc::Receiver<Result<IrohH3Connection, Error>>,
}

impl H3IrohAcceptor {
    pub fn new() -> (Self, mpsc::Sender<Result<IrohH3Connection, Error>>) {
        let (sender, receiver) = mpsc::channel(1024);
        (Self { receiver }, sender)
    }

    pub async fn accept_loop(endpoint: iroh::Endpoint, sender: mpsc::Sender<Result<IrohH3Connection, Error>>) {
        loop {
            match endpoint.accept().await {
                Some(incoming) => {
                    match incoming.await {
                        Ok(conn) => {
                            let iroh_conn = IrohH3Connection::new(conn);
                            if sender.send(Ok(iroh_conn)).await.is_err() {
                                break;
                            }
                        }
                        Err(e) => {
                            tracing::warn!("incoming connection error: {}", e);
                            let _ = sender.send(Err(Box::new(e) as Error)).await;
                        }
                    }
                }
                None => break,
            }
        }
    }
}

impl Default for H3IrohAcceptor {
    fn default() -> Self {
        panic!("H3IrohAcceptor must be created with new() to get the sender")
    }
}

impl h3_util::server::H3Acceptor for H3IrohAcceptor {
    type CONN = iroh_h3::Connection;
    type OS = iroh_h3::OpenStreams;
    type SS = iroh_h3::SendStream<Bytes>;
    type RS = iroh_h3::RecvStream;
    type BS = iroh_h3::BidiStream<Bytes>;

    async fn accept(&mut self) -> Result<Option<Self::CONN>, h3_util::Error> {
        std::pin::Pin::new(self).await
    }
}

impl Future for H3IrohAcceptor {
    type Output = Result<Option<IrohH3Connection>, Error>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        match self.receiver.poll_recv(cx) {
            Poll::Ready(Some(Ok(conn))) => Poll::Ready(Ok(Some(conn))),
            Poll::Ready(Some(Err(_))) => Poll::Ready(Ok(None)),
            Poll::Ready(None) => Poll::Ready(Ok(None)),
            Poll::Pending => Poll::Pending,
        }
    }
}
