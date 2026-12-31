//! Requests, responses and results that arrive later. Nothing here touches the
//! platform; [`crate::App::http`] does the sending.

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll, Waker},
    time::Duration,
};

struct Slot<T> {
    value: Option<T>,
    done: bool,
    waker: Option<Waker>,
}

fn lock<T>(slot: &Mutex<Slot<T>>) -> MutexGuard<'_, Slot<T>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Work running on another thread. In a frame loop call [`Pending::take`] each
/// frame; in async code `.await` it.
pub struct Pending<T>(Arc<Mutex<Slot<T>>>);

impl<T: Send + 'static> Pending<T> {
    /// Runs `work` on its own thread.
    pub fn spawn(work: impl FnOnce() -> T + Send + 'static) -> Self {
        let slot = Arc::new(Mutex::new(Slot { value: None, done: false, waker: None }));
        let other = slot.clone();
        std::thread::spawn(move || {
            let value = work();
            let waker = {
                let mut slot = lock(&other);
                slot.value = Some(value);
                slot.done = true;
                slot.waker.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        });
        Self(slot)
    }

    /// The result, once: `None` while still working and after it was taken.
    pub fn take(&self) -> Option<T> {
        lock(&self.0).value.take()
    }

    pub fn is_done(&self) -> bool {
        lock(&self.0).done
    }
}

impl<T: Send + 'static> Future for Pending<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        let mut slot = lock(&self.0);
        match slot.value.take() {
            Some(value) => Poll::Ready(value),
            None => {
                slot.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// An HTTP or HTTPS request.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// For connecting, and for each wait on data.
    pub timeout: Duration,
    /// A longer response is an error, so it cannot use up memory.
    pub max_bytes: usize,
}

impl Request {
    pub fn new(method: &str, url: &str) -> Self {
        Self {
            method: method.to_uppercase(),
            url: url.to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
            timeout: Duration::from_secs(15),
            max_bytes: 32 << 20,
        }
    }

    pub fn get(url: &str) -> Self {
        Self::new("GET", url)
    }

    pub fn post(url: &str) -> Self {
        Self::new("POST", url)
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn body(mut self, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self.header("Content-Type", content_type)
    }

    pub fn json(self, json: &str) -> Self {
        self.body("application/json", json)
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// Any answer from the server, including 404 and 500.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// The status is in the 200s.
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body as UTF-8, with anything invalid replaced.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The first header of this name, ignoring case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkKind {
    Offline,
    Wifi,
    Cellular,
    Ethernet,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    pub kind: NetworkKind,
    /// The system has confirmed that the internet is reachable.
    pub internet: bool,
    /// Data may cost money; hold back large downloads.
    pub metered: bool,
    pub vpn: bool,
}

/// A device paired in the system settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    pub name: String,
    pub address: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Wake;

    struct Unpark(std::thread::Thread);

    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    #[test]
    fn pending_can_be_polled_or_awaited() {
        let (send, receive) = std::sync::mpsc::channel();
        let pending = Pending::spawn(move || receive.recv().unwrap_or(0));
        assert_eq!((pending.take(), pending.is_done()), (None, false));
        send.send(7).unwrap();
        while !pending.is_done() {
            std::thread::yield_now();
        }
        assert_eq!((pending.take(), pending.take()), (Some(7), None));

        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut context = Context::from_waker(&waker);
        let mut future = Pending::spawn(|| 3);
        loop {
            match Pin::new(&mut future).poll(&mut context) {
                Poll::Ready(value) => break assert_eq!(value, 3),
                Poll::Pending => std::thread::park(),
            }
        }
    }

    #[test]
    fn builds_requests_and_reads_headers() {
        let request = Request::new("post", "https://x").json("{}");
        assert_eq!(request.method, "POST");
        assert_eq!(request.headers, [("Content-Type".into(), "application/json".into())]);
        let response = Response { status: 204, headers: vec![("ETag".into(), "a".into())], body: vec![] };
        assert!(response.ok());
        assert_eq!(response.header("etag"), Some("a"));
    }
}
