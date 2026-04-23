# Test Research: tonic_iroh Integration Tests

## Current State

- `tonic_iroh` compiles successfully (`cargo build` passes).
- It contains a server-side bridge from iroh QUIC → h3 → tonic services.
- **No tests, no protos, no client-side connector exist yet.**

## Files

| File | Purpose | Status |
|------|---------|--------|
| `src/lib.rs` | Re-exports `H3IrohAcceptor` and `IrohH3Server` | OK |
| `src/acceptor.rs` | `H3IrohAcceptor` — an async stream of incoming `iroh_h3::Connection`s from an `iroh::Endpoint` | OK |
| `src/server.rs` | `IrohH3Server` — manually bridges h3 request streams into `tonic::Service` calls | Compiles, but may have runtime body-framing issues (see Gaps) |

## Architecture

### Stack

```
tonic gRPC service
        ↓
    tonic-h3 (server::H3Router, client::H3Channel)
        ↓
    h3-util (server::H3Acceptor, client::H3Connector)
        ↓
    h3 (HTTP/3 protocol)
        ↓
    iroh-h3 (h3::quic::Connection over iroh::endpoint::Connection)
        ↓
    iroh (QUIC + P2P endpoint)
```

### Key Types

- **`iroh_h3::Connection`** — wraps `iroh::endpoint::Connection`, implements `h3::quic::Connection<Bytes>`.
- **`iroh_h3::OpenStreams`** — implements `h3::quic::OpenStreams<Bytes>`.
- **`iroh_h3::BidiStream<Bytes>`** / **`iroh_h3::RecvStream`** / **`iroh_h3::SendStream<Bytes>`** — h3 stream types.
- **`h3_util::server::H3Acceptor`** — trait requiring `accept(&mut self) -> Result<Option<CONN>, Error>`.
- **`h3_util::client::H3Connector`** — trait requiring `connect(&self) -> Result<CONN, Error>`.
- **`tonic_h3::server::H3Router`** — runs `tonic::service::Routes` on any `H3Acceptor`.
- **`tonic_h3::H3Channel<C>`** — alias for `h3_util::client::H3Connection<C, tonic::body::Body>`; usable as a tonic `Channel`.

## What Needs to Be Built

### 1. Proto File

Create `proto/echo.proto` with a simple service so we can generate a real tonic client + server.

Example:
```protobuf
syntax = "proto3";
package echo;

service Echo {
  rpc SayHello (HelloRequest) returns (HelloResponse);
}

message HelloRequest { string name = 1; }
message HelloResponse { string message = 1; }
```

### 2. `build.rs`

Add `tonic-build` as a build-dependency and compile the proto.

### 3. Client-Side Iroh Connector (`src/client.rs`)

Implement `h3_util::client::H3Connector` for an iroh-backed connector.

```rust
#[derive(Clone)]
pub struct IrohH3Connector {
    endpoint: iroh::Endpoint,
    node_id: iroh::NodeId,
}

impl h3_util::client::H3Connector for IrohH3Connector {
    type CONN = iroh_h3::Connection;
    type OS  = iroh_h3::OpenStreams;
    type SS  = iroh_h3::SendStream<Bytes>;
    type RS  = iroh_h3::RecvStream;
    type BS  = iroh_h3::BidiStream<Bytes>;

    async fn connect(&self) -> Result<Self::CONN, h3_util::Error> {
        let conn = self.endpoint.connect(self.node_id, b"h3").await?;
        Ok(iroh_h3::Connection::new(conn))
    }
}
```

### 4. Server-Side Acceptor Update (`src/acceptor.rs`)

Make `H3IrohAcceptor` implement `h3_util::server::H3Acceptor` so it can be used with `tonic_h3::server::H3Router`.

```rust
impl h3_util::server::H3Acceptor for H3IrohAcceptor {
    type CONN = iroh_h3::Connection;
    type OS  = iroh_h3::OpenStreams;
    type SS  = iroh_h3::SendStream<Bytes>;
    type RS  = iroh_h3::RecvStream;
    type BS  = iroh_h3::BidiStream<Bytes>;

    async fn accept(&mut self) -> Result<Option<Self::CONN>, h3_util::Error> {
        std::pin::Pin::new(self).await
    }
}
```

### 5. Server Wrapper Update (`src/server.rs`)

Replace the manual h3 loop with `tonic_h3::server::H3Router`.

```rust
pub async fn serve(self, routes: tonic::service::Routes) -> Result<(), crate::Error> {
    let (mut acceptor, tx) = super::acceptor::H3IrohAcceptor::new();
    let endpoint = self.endpoint.clone();
    tokio::spawn(super::acceptor::H3IrohAcceptor::accept_loop(endpoint, tx));

    tonic_h3::server::H3Router::new(routes).serve(acceptor).await
}
```

*Rationale:* The manual loop in `server.rs` re-implements what `axum_h3` (and therefore `tonic_h3`) already does, and it may mishandle body framing. Using `H3Router` is safer.

### 6. Integration Test (`tests/integration_test.rs`)

**Test flow:**

1. **Create server endpoint** with ALPN `b"h3"`.
2. **Get its `NodeId`** (the ed25519 public key).
3. **Build a tonic `EchoServer`** and serve it via `IrohH3Server`.
4. **Create client endpoint**.
5. **"Pass" the `NodeId`** to the client (in-memory, since this is a test).
6. **Build `IrohH3Connector`** → `tonic_h3::H3Channel::new(connector, uri)` → `EchoClient`.
7. **Call `SayHello`** and assert the response.

**Iroh endpoint setup:**

```rust
let server_ep = iroh::Endpoint::builder()
    .alpns(vec![b"h3".to_vec()])
    .bind().await?;

let client_ep = iroh::Endpoint::builder()
    .bind().await?;
```

**Client channel setup:**

```rust
let connector = tonic_iroh::client::IrohH3Connector::new(client_ep, server_node_id);
let uri = http::Uri::builder()
    .scheme("https")
    .authority("localhost")
    .path_and_query("/")
    .build()?;

let channel = tonic_h3::H3Channel::new(connector, uri);
let mut client = echo_client::EchoClient::new(channel);
```

## Open Gaps / Risks

| Gap | Detail |
|-----|--------|
| **Body framing** | The existing manual `server.rs` loop may not correctly stream gRPC bodies. Switching to `tonic_h3::H3Router` mitigates this. |
| **ALPN** | Both endpoints must agree on `b"h3"`. The server endpoint **must** be created with `.alpns(vec![b"h3".to_vec()])`. |
| **Local discovery** | `endpoint.connect(node_id, alpn)` may need direct addresses or a local relay to find the peer. If the test runs entirely offline, we may need to supply `DirectAddr` or use `NodeAddr`. In iroh 0.97, `NodeId` alone might not be sufficient for localhost-only discovery without DHT/relay. We may need `server_ep.node_addr().await` to get direct addresses and pass the full `NodeAddr` to the client. |
| **h3-util dependency** | We need to add `h3-util = "0.0.5"` directly to `Cargo.toml` because `tonic-h3` does not re-export the trait definitions. |
| **tokio runtime** | Integration tests need `#[tokio::test]`; ensure `tokio/macros` feature is enabled. |

## Dependencies to Add

- `h3-util = "0.0.5"` (runtime)
- `tonic-build = "0.14"` (build-dependency)

## Suggested Test Plan

1. **Phase 1 — Basic Echo:** One server, one client, NodeId passed in-memory, single `SayHello` RPC.
2. **Phase 2 — Discovery RPC:** A `Discovery` service that returns the server's `NodeId`; client calls it first, then uses the returned ID to connect to a second `Echo` service. This matches the user's original idea of "passing the iroh EndpointID over some kind of RPC."

## Reference Commands

```bash
# Build
cargo build

# Run integration tests
cargo test --test integration_test
```
