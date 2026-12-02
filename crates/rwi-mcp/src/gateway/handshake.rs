//! Pre-initialize JSON-RPC compatibility wrapper for strict MCP clients.
//!
//! Some hosts (such as Antigravity) probe extension methods like `server/discover`
//! before sending `initialize`. `rmcp::serve_server` terminates the connection if
//! the first inbound message is not `initialize`. This wrapper answers pre-init
//! probe requests with standard JSON-RPC `-32601 Method not found` (or `{}` for
//! `ping`) without closing the transport, then forwards `initialize` and all
//! subsequent traffic unchanged.

use rmcp::{
    ErrorData, RoleServer,
    model::{ClientRequest, ErrorCode, JsonRpcMessage, ServerResult},
    service::{RxJsonRpcMessage, TxJsonRpcMessage},
    transport::{IntoTransport, Transport},
};

pub(super) fn canonical_tool_name(name: &str) -> Option<String> {
    if name.contains('.') {
        return None;
    }
    for prefix in ["computer", "browser", "terminal"] {
        if let Some(rest) = name.strip_prefix(prefix).and_then(|s| s.strip_prefix('_'))
            && !rest.is_empty()
        {
            return Some(format!("{prefix}.{rest}"));
        }
    }
    None
}

pub(super) fn transport<T, E, A>(transport: T) -> impl Transport<RoleServer, Error = E> + 'static
where
    T: IntoTransport<RoleServer, E, A>,
    E: std::error::Error + Send + Sync + 'static,
{
    PreInitTransport {
        inner: transport.into_transport(),
        seen_initialize: false,
    }
}

struct PreInitTransport<T> {
    inner: T,
    seen_initialize: bool,
}

impl<T: Transport<RoleServer>> Transport<RoleServer> for PreInitTransport<T> {
    type Error = T::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl std::future::Future<Output = Result<(), Self::Error>> + Send + 'static {
        self.inner.send(item)
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        if self.seen_initialize {
            return self.inner.receive().await;
        }
        loop {
            let msg = self.inner.receive().await?;
            match msg {
                JsonRpcMessage::Request(ref req)
                    if matches!(req.request, ClientRequest::InitializeRequest(_)) =>
                {
                    self.seen_initialize = true;
                    return Some(msg);
                }
                JsonRpcMessage::Request(req) => {
                    let reply = match req.request {
                        ClientRequest::PingRequest(_) => {
                            JsonRpcMessage::response(ServerResult::empty(()), req.id)
                        }
                        _ => JsonRpcMessage::error(
                            ErrorData::new(ErrorCode::METHOD_NOT_FOUND, "Method not found", None),
                            Some(req.id),
                        ),
                    };
                    if self.inner.send(reply).await.is_err() {
                        return None;
                    }
                }
                // Drop pre-init notifications cleanly so `rmcp` still sees `initialize` first.
                JsonRpcMessage::Notification(_) => continue,
                other => return Some(other),
            }
        }
    }

    async fn close(&mut self) -> Result<(), Self::Error> {
        self.inner.close().await
    }
}
