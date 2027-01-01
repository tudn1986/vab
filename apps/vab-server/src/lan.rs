use axum::Router;
use axum::extract::ConnectInfo;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use hyper_util::server::graceful::{GracefulShutdown, Watcher};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt;

pub async fn serve(
    listener: TcpListener,
    app: Router,
    acceptor: TlsAcceptor,
    ca_der: Option<Arc<Vec<u8>>>,
    stop: tokio::sync::oneshot::Receiver<()>,
) {
    let graceful = GracefulShutdown::new();
    let mut stop = stop;
    loop {
        let (stream, peer) = tokio::select! {
            r = listener.accept() => match r {
                Ok(x) => x,
                Err(e) => {
                    tracing::warn!("accept: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
            _ = &mut stop => break,
        };
        let (app, acceptor, ca, watcher) = (
            app.clone(),
            acceptor.clone(),
            ca_der.clone(),
            graceful.watcher(),
        );
        tokio::spawn(async move {
            if let Err(e) = connection(stream, peer, app, acceptor, ca, watcher).await {
                tracing::debug!("connection {peer}: {e}");
            }
        });
    }
    tokio::select! {
        () = graceful.shutdown() => {}
        () = tokio::time::sleep(Duration::from_secs(5)) => {}
    }
}

async fn connection(
    stream: TcpStream,
    peer: SocketAddr,
    app: Router,
    acceptor: TlsAcceptor,
    ca: Option<Arc<Vec<u8>>>,
    watcher: Watcher,
) -> anyhow::Result<()> {
    let mut first = [0u8; 1];
    let n = tokio::time::timeout(Duration::from_secs(15), stream.peek(&mut first)).await??;
    if n == 0 {
        return Ok(());
    }
    let svc = hyper::service::service_fn(move |mut req: hyper::Request<hyper::body::Incoming>| {
        req.extensions_mut().insert(ConnectInfo(peer));
        let app = app.clone();
        async move { app.oneshot(req).await }
    });
    let builder = Builder::new(TokioExecutor::new());
    if first[0] == 0x16 {
        let tls = tokio::time::timeout(Duration::from_secs(15), acceptor.accept(stream)).await??;
        let conn = builder.serve_connection_with_upgrades(TokioIo::new(tls), svc);
        watcher
            .watch(conn)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    } else if peer.ip().is_loopback() {
        let conn = builder.serve_connection_with_upgrades(TokioIo::new(stream), svc);
        watcher
            .watch(conn)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    } else {
        plain_from_lan(stream, ca.as_deref().map(Vec::as_slice)).await?;
    }
    Ok(())
}

fn request_target(head: &str) -> Option<(&str, &str)> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (_method, path) = (first.next()?, first.next()?);
    let host = lines.find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case("host").then(|| v.trim())
    })?;
    let ok_host = !host.is_empty()
        && host.len() <= 255
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    let ok_path =
        path.starts_with('/') && path.len() <= 2048 && path.chars().all(|c| c.is_ascii_graphic());
    (ok_host && ok_path).then_some((path, host))
}

async fn plain_from_lan(mut stream: TcpStream, ca: Option<&[u8]>) -> anyhow::Result<()> {
    let mut buf = vec![0u8; 8192];
    let mut len = 0;
    while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") && len < buf.len() {
        let n =
            tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buf[len..])).await??;
        if n == 0 {
            break;
        }
        len += n;
    }
    let head = String::from_utf8_lossy(&buf[..len]);
    let reply = match (request_target(&head), ca) {
        (Some(("/vab-ca.crt", _)), Some(der)) => {
            let mut r = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-x509-ca-cert\r\nContent-Disposition: attachment; filename=\"vab-ca.crt\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                der.len()
            )
            .into_bytes();
            r.extend_from_slice(der);
            r
        }
        (Some((path, host)), _) => format!(
            "HTTP/1.1 301 Moved Permanently\r\nLocation: https://{host}{path}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into_bytes(),
        (None, _) => b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
    };
    stream.write_all(&reply).await?;
    stream.shutdown().await.ok();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::request_target;

    #[test]
    fn plain_requests_from_the_lan_are_read_safely() {
        assert_eq!(
            request_target("GET /dang-nhap?x=1 HTTP/1.1\r\nHost: 192.168.1.10:8686\r\n\r\n"),
            Some(("/dang-nhap?x=1", "192.168.1.10:8686"))
        );
        assert_eq!(
            request_target("GET / HTTP/1.1\r\nhost: [fe80::1]:8686\r\n\r\n"),
            Some(("/", "[fe80::1]:8686"))
        );
        assert_eq!(
            request_target("GET / HTTP/1.1\r\nHost: evil.vn/\"x\r\n\r\n"),
            None
        );
        assert_eq!(
            request_target("GET http://x/ HTTP/1.1\r\nHost: a\r\n\r\n"),
            None
        );
        assert_eq!(request_target("GET / HTTP/1.1\r\n\r\n"), None);
    }
}
