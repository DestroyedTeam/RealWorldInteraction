//! Stdio transport entrypoint and bounded shutdown orchestration for the MCP gateway.
use super::*;

pub fn run_with_options(
    path: Option<&Path>,
    cli_surface: Option<rwi_native_link::device::ToolSurfaceMode>,
) -> io::Result<()> {
    let profile = match path {
        Some(path) => rwi_link_trust::read_private(path, 65536)
            .and_then(|b| serde_json::from_slice(&b).map_err(io::Error::other)),
        None => Ok(AdapterProfile::default()),
    };
    let gateway = Gateway::new_with_surface(profile, cli_surface);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()?;
    let result = runtime.block_on(async {
        use tokio::io::{AsyncWriteExt, BufReader};
        let (mut bounded_write, bounded_read) =
            tokio::io::duplex(rwi_native_link::device::REQUEST_CAP);
        let shutdown = gateway.shutdown.clone();
        let feed = tokio::spawn(async move {
            let _stop = shutdown::Stop(shutdown);
            let mut input = BufReader::new(tokio::io::stdin());
            while let Some(raw) =
                rwi_native_link::wire::read_frame(&mut input, rwi_native_link::device::REQUEST_CAP)
                    .await?
            {
                bounded_write.write_all(&raw).await?;
            }
            Ok::<_, io::Error>(())
        });
        struct Abort(tokio::task::AbortHandle);
        impl Drop for Abort {
            fn drop(&mut self) {
                self.0.abort();
            }
        }
        let _abort = Abort(feed.abort_handle());
        let service = gateway
            .clone()
            .serve(handshake::transport(
                (bounded_read, tokio::io::stdout()),
                gateway.saw_pre_init_probe.clone(),
            ))
            .await
            .map_err(io::Error::other)?;
        let result = service.waiting().await.map_err(io::Error::other);
        gateway.close().await;
        result.map(|_| ())
    });
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    result
}
