//! Accepts connections. Stands in for `axum::serve` to cap headers and connections, and to drop readers that stopped reading.
use axum::Router;
use hyper::service::Service;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{ready, Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::time::{sleep, Instant, Sleep};

const CONNECTIONS: usize = 256;
const HEADERS: usize = 32 * 1024;
const IDLE: Duration = Duration::from_secs(60);
/// How long a new connection has to send its first request, whole headers and all.
const FIRST: Duration = Duration::from_secs(5);
/// How long to wait for a client that does not read its answer.
pub const STALLED: Duration = Duration::from_secs(30);

pub fn listen(at: SocketAddr) -> io::Result<TcpListener> {
    let s = if at.is_ipv4() { TcpSocket::new_v4() } else { TcpSocket::new_v6() }?;
    // On Windows this option lets another program take the port over, so it stays off there.
    #[cfg(not(windows))]
    s.set_reuseaddr(true)?;
    s.bind(at)?;
    s.listen(256)
}

/// A connection with a deadline for the other side to take what is written.
struct WithDeadline {
    io: TcpStream,
    timer: Pin<Box<Sleep>>,
    limit: Duration,
    waiting: bool,
}
impl WithDeadline {
    fn watch<T>(&mut self, cx: &mut Context<'_>, r: Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        if r.is_ready() {
            self.waiting = false;
            return r;
        }
        if !self.waiting {
            self.waiting = true;
            let until = Instant::now() + self.limit;
            self.timer.as_mut().reset(until);
        }
        ready!(self.timer.as_mut().poll(cx));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}
impl AsyncRead for WithDeadline {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, b)
    }
}
impl AsyncWrite for WithDeadline {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[u8]) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut self.io).poll_write(cx, b);
        self.watch(cx, r)
    }
    fn poll_write_vectored(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[io::IoSlice<'_>]) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut self.io).poll_write_vectored(cx, b);
        self.watch(cx, r)
    }
    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

pub async fn serve(l: TcpListener, r: Router, stalled: Duration) {
    let slots = Arc::new(tokio::sync::Semaphore::new(CONNECTIONS));
    let service = TowerToHyperService::new(r);
    loop {
        let Ok(slot) = slots.clone().acquire_owned().await else { return };
        let io = match l.accept().await {
            Ok((io, _)) => io,
            Err(e) => {
                eprintln!("could not accept a connection: {e}");
                sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let _ = io.set_nodelay(true);
        let asked = Arc::new(AtomicBool::new(false));
        let service = {
            let (asked, service) = (asked.clone(), service.clone());
            hyper::service::service_fn(move |r| {
                asked.store(true, Ordering::Relaxed);
                service.call(r)
            })
        };
        let io = WithDeadline { io, timer: Box::pin(sleep(stalled)), limit: stalled, waiting: false };
        let c = hyper::server::conn::http1::Builder::new().timer(TokioTimer::new()).header_read_timeout(IDLE).max_buf_size(HEADERS).serve_connection(TokioIo::new(io), service);
        tokio::spawn(async move {
            let _slot = slot;
            tokio::pin!(c);
            // A client that hangs up is not our error. One that says nothing gives its place to the next.
            if tokio::time::timeout(FIRST, &mut c).await.is_err() && asked.load(Ordering::Relaxed) {
                let _ = c.await;
            }
        });
    }
}
