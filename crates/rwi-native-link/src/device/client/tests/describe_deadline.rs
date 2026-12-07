//! Owned loopback mTLS tests for the shared Describe deadline budget.
use super::reconnect::{accept, keepalive, no_more_connections};
use super::*;

#[tokio::test]
async fn stale_keepalive_describe_blackhole_fails_within_shared_describe_deadline() {
    let (case, listener) = Case::new().await;
    let tls = keepalive(&case);
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        let mut stream = accept(&listener, tls).await;
        let warm = raw_request(&mut stream).await;
        write(&mut stream, &reply(warm), RESPONSE_CAP)
            .await
            .unwrap();
        let stalled = raw_request(&mut stream).await;
        assert_eq!(stalled.id, "stalled-describe");
        // Hold the socket open without replying until the test completes.
        let _ = done_rx.await;
    });
    let client = case.client();
    client.call(&request("warm", Call::Describe)).await.unwrap();
    let started = std::time::Instant::now();
    let err = client
        .call(&request("stalled-describe", Call::Describe))
        .await
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(err.to_string(), "device_call_timeout_effect_unknown");
    assert!(
        elapsed < Duration::from_millis(2400),
        "blackholed reused Describe must fail within shared 1.5s budget, took {elapsed:?}"
    );
    assert!(client.shared.control.idle.lock().unwrap().is_empty());
    assert_eq!(client.transport_stats().describe_reconnect_attempts, 0);
    let _ = done_tx.send(());
    task.await.unwrap();
}

#[tokio::test]
async fn describe_disconnect_then_stalled_reconnect_shares_single_deadline() {
    let (case, listener) = Case::new().await;
    let tls = keepalive(&case);
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        let mut first = accept(&listener, tls.clone()).await;
        let warm = raw_request(&mut first).await;
        write(&mut first, &reply(warm), RESPONSE_CAP).await.unwrap();
        let query = raw_request(&mut first).await;
        assert_eq!(query.id, "shared-budget");
        // Consume 1100ms before disconnecting, leaving ~400ms for reconnect + exchange.
        // Under a per-stage 1500ms bug this would take >= 2600ms (> 1900ms assertion).
        tokio::time::sleep(Duration::from_millis(1100)).await;
        first.shutdown().await.unwrap();
        let mut second = accept(&listener, tls).await;
        let _retried = raw_request(&mut second).await;
        let _ = done_rx.await;
    });
    let client = case.client();
    client.call(&request("warm", Call::Describe)).await.unwrap();
    let started = std::time::Instant::now();
    let err = client
        .call(&request("shared-budget", Call::Describe))
        .await
        .unwrap_err();
    let elapsed = started.elapsed();
    assert!(
        err.to_string().contains("describe_reconnect_failed"),
        "expected reconnect failure detail, got: {err}"
    );
    assert!(
        elapsed < Duration::from_millis(1900),
        "attempt + reconnect must share ONE 1.5s deadline (discriminative < 1900ms), took {elapsed:?}"
    );
    assert_eq!(client.transport_stats().describe_reconnect_attempts, 1);
    let _ = done_tx.send(());
    task.await.unwrap();
}

#[tokio::test]
async fn describe_stalled_reconnect_tls_handshake_respects_shared_deadline() {
    let (case, listener) = Case::new().await;
    let tls = keepalive(&case);
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        let mut first = accept(&listener, tls).await;
        let warm = raw_request(&mut first).await;
        write(&mut first, &reply(warm), RESPONSE_CAP).await.unwrap();
        let _query = raw_request(&mut first).await;
        tokio::time::sleep(Duration::from_millis(1100)).await;
        first.shutdown().await.unwrap();
        // Accept raw TCP on reconnect without answering TLS ClientHello.
        let (_stalled_tcp, _) = listener.accept().await.unwrap();
        let _ = done_rx.await;
    });
    let client = case.client();
    client.call(&request("warm", Call::Describe)).await.unwrap();
    let started = std::time::Instant::now();
    let err = client
        .call(&request("stalled-tls", Call::Describe))
        .await
        .unwrap_err();
    let elapsed = started.elapsed();
    assert!(
        err.to_string().contains("describe_reconnect_failed"),
        "expected reconnect failure detail, got: {err}"
    );
    assert!(
        elapsed < Duration::from_millis(1900),
        "stalled TLS reconnect must stay within shared 1.5s deadline, took {elapsed:?}"
    );
    assert_eq!(client.transport_stats().describe_reconnect_attempts, 1);
    let _ = done_tx.send(());
    task.await.unwrap();
}

#[tokio::test]
async fn describe_budget_exhausted_before_disconnect_skips_reconnect() {
    let (case, listener) = Case::new().await;
    let tls = keepalive(&case);
    let task = tokio::spawn(async move {
        let mut first = accept(&listener, tls).await;
        let warm = raw_request(&mut first).await;
        write(&mut first, &reply(warm), RESPONSE_CAP).await.unwrap();
        let _query = raw_request(&mut first).await;
        // Delay shutdown beyond DESCRIBE_CONNECT_TIMEOUT (1500ms).
        tokio::time::sleep(Duration::from_millis(1700)).await;
        let _ = first.shutdown().await;
        no_more_connections(&listener).await;
    });
    let client = case.client();
    client.call(&request("warm", Call::Describe)).await.unwrap();
    let started = std::time::Instant::now();
    let err = client
        .call(&request("expired-first-leg", Call::Describe))
        .await
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(err.to_string(), "device_call_timeout_effect_unknown");
    assert!(
        elapsed < Duration::from_millis(1900),
        "expired first leg must fail within shared 1.5s deadline, took {elapsed:?}"
    );
    assert_eq!(client.transport_stats().describe_reconnect_attempts, 0);
    task.await.unwrap();
}

#[tokio::test]
async fn describe_permit_wait_counts_against_shared_deadline_and_preserves_work_pool() {
    let (case, listener) = Case::new().await;
    let (entered_tx, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(Semaphore::new(0));
    let held = release.clone();
    let _server = case.serve(listener, move |_, r| {
        let entered_tx = entered_tx.clone();
        let held = held.clone();
        async move {
            if matches!(r.call, Call::CloseContext) {
                let _ = entered_tx.send(());
                held.acquire().await.unwrap().forget();
            }
            reply(r)
        }
    });
    let client = case.client();
    // Warm one healthy work-lane keepalive connection.
    client
        .call(&request("warm-work", Call::OpenContext))
        .await
        .unwrap();
    assert_eq!(client.shared.work.idle.lock().unwrap().len(), 1);
    // Saturate both control-lane permits.
    let mut blockers = tokio::task::JoinSet::new();
    for i in 0..2 {
        let c = client.clone();
        blockers.spawn(async move {
            c.call(&request(&format!("block-ctrl-{i}"), Call::CloseContext))
                .await
        });
    }
    for _ in 0..2 {
        tokio::time::timeout(Duration::from_secs(2), entered_rx.recv())
            .await
            .unwrap()
            .unwrap();
    }
    let started = std::time::Instant::now();
    let err = client
        .call(&request("permit-starved", Call::Describe))
        .await
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(err.to_string(), "device_pool_busy_not_sent");
    assert!(
        elapsed < Duration::from_millis(1900),
        "permit-starved Describe must fail within 1.5s, took {elapsed:?}"
    );
    // Healthy work-lane pool must NOT have been wiped by local Describe timeout.
    assert_eq!(client.shared.work.idle.lock().unwrap().len(), 1);
    assert_eq!(client.transport_stats().pool_invalidations, 0);
    release.add_permits(2);
    while let Some(done) = blockers.join_next().await {
        done.unwrap().unwrap();
    }
}

#[tokio::test]
async fn describe_connect_timeout_after_permit_wait_reaches_local_not_sent_and_preserves_work_pool()
{
    let (case, listener) = Case::new().await;
    let keepalive_tls = keepalive(&case);
    let oneshot_tls = case.server_tls.clone();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let (ctrl_entered_tx, mut ctrl_entered_rx) = tokio::sync::mpsc::unbounded_channel();
    let ctrl_release = Arc::new(Semaphore::new(0));
    let ctrl_held = ctrl_release.clone();
    let task = tokio::spawn(async move {
        // 1. Accept healthy keepalive work connection and reply to warm OpenContext.
        let mut work = accept(&listener, keepalive_tls).await;
        let r = raw_request(&mut work).await;
        write(&mut work, &reply(r), RESPONSE_CAP).await.unwrap();
        // 2. Accept 2 non-keepalive control connections that hold permits for ~1100ms,
        //    so when they reply they are NOT pooled into control.idle and the waiting
        //    Describe must open a fresh TCP+TLS socket with ~400ms remaining.
        let mut c1 = accept(&listener, oneshot_tls.clone()).await;
        let r1 = raw_request(&mut c1).await;
        let _ = ctrl_entered_tx.send(());
        let mut c2 = accept(&listener, oneshot_tls).await;
        let r2 = raw_request(&mut c2).await;
        let _ = ctrl_entered_tx.send(());
        let h = ctrl_held.clone();
        let reply_controls = tokio::spawn(async move {
            h.acquire().await.unwrap().forget();
            write(&mut c1, &reply(r1), RESPONSE_CAP).await.unwrap();
            let _ = c1.shutdown().await;
            write(&mut c2, &reply(r2), RESPONSE_CAP).await.unwrap();
            let _ = c2.shutdown().await;
        });
        // 3. Accept the fresh Describe TCP socket WITHOUT TLS handshake so
        //    `connect_with_timeout` inside `attempt()` expires locally on the
        //    remaining ~400ms budget.
        let (_stalled_tcp, _) = listener.accept().await.unwrap();
        let _ = done_rx.await;
        let _ = reply_controls.await;
        drop(work);
    });
    let client = case.client();
    client
        .call(&request("warm-work", Call::OpenContext))
        .await
        .unwrap();
    assert_eq!(client.shared.work.idle.lock().unwrap().len(), 1);
    let mut blockers = tokio::task::JoinSet::new();
    for i in 0..2 {
        let c = client.clone();
        blockers.spawn(async move {
            c.call(&request(&format!("ctrl-{i}"), Call::CloseContext))
                .await
        });
    }
    for _ in 0..2 {
        tokio::time::timeout(Duration::from_secs(2), ctrl_entered_rx.recv())
            .await
            .unwrap()
            .unwrap();
    }
    // Release control permits after 1100ms so Describe acquires a permit with ~400ms
    // remaining and enters `connect_with_timeout` -> `Failure::local_not_sent`.
    let rel = ctrl_release.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        rel.add_permits(1);
    });
    let started = std::time::Instant::now();
    let err = client
        .call(&request("connect-after-permit", Call::Describe))
        .await
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(err.to_string(), "device_connect_timeout_not_sent");
    assert!(
        elapsed < Duration::from_millis(1900),
        "permit wait + connect timeout must share ONE 1.5s budget, took {elapsed:?}"
    );
    // Discriminative assertion: if `client.rs` called `retire(&generation)` on local connect
    // timeout, `pool_invalidations` would be >= 1 and `work.idle` would be wiped to 0.
    assert_eq!(client.transport_stats().pool_invalidations, 0);
    assert_eq!(client.shared.work.idle.lock().unwrap().len(), 1);
    let _ = done_tx.send(());
    while let Some(done) = blockers.join_next().await {
        done.unwrap().unwrap();
    }
    task.await.unwrap();
}
