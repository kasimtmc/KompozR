//! The platform's engine natively: the core HTTP layer's `http_execute` (libcurl on Linux, WinHTTP on Windows,
//! NSURLSession on Apple systems, HttpEngine or HttpURLConnection on Android) on a thread of each exchange's own. The
//! answer's head comes back to the call's future; its body goes through a bounded pipe (the thread waits while the
//! reader is behind, stops as the reader is dropped or the call is cancelled).

use super::{EngineCapabilities, HttpClientEngine};
use crate::channel::{ByteReadChannel, ByteWriter};
use crate::content::OutgoingContent;
use crate::exception::HttpException;
use crate::headers::HeadersBuilder;
use crate::request::{CancelToken, HttpRequestData, LocalBoxFuture, ProgressListener};
use crate::response::{HttpProtocolVersion, HttpResponseData};
use crate::status::HttpStatusCode;
use crate::url::Url;
use kompoz_platform_sys::http::{self as core, HttpExchange, HttpHead, HttpRequestBody};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::time::SystemTime;

pub(crate) struct PlatformEngine;

impl HttpClientEngine for PlatformEngine {
    fn name(&self) -> String {
        format!("platform ({:?})", core::platform_http_features().client)
    }

    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities { follows_redirects: true, keeps_timeouts: true }
    }

    fn web_socket(
        &self,
        request: HttpRequestData,
        options: crate::websocket::WebSocketOptions,
    ) -> LocalBoxFuture<'static, Result<(HttpResponseData, crate::websocket::EngineWebSocket), HttpException>> {
        crate::websocket::platform::connect(request, options)
    }

    fn execute(&self, request: HttpRequestData) -> LocalBoxFuture<'static, Result<HttpResponseData, HttpException>> {
        let slot = Arc::new(Mutex::new(HeadSlot::default()));
        let cancel = request.cancel.clone();
        {
            // (a cancel wakes the call's future waiting for the head)
            let slot = slot.clone();
            cancel.on_cancel(move || {
                HeadSlot::answer(&slot, Err(HttpException::Cancelled));
            });
        }
        let worker = slot.clone();
        let started = std::thread::Builder::new().name("kompoz-http".into()).spawn(move || exchange(request, worker));
        if let Err(e) = started {
            return Box::pin(std::future::ready(Err(HttpException::Io(format!("no thread for the exchange: {e}")))));
        }
        Box::pin(std::future::poll_fn(move |cx| {
            let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
            match s.answer.take() {
                Some(a) => Poll::Ready(a),
                None => {
                    s.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }))
    }
}

/// Where the worker leaves the answer's head (or why there is none) for the call's future.
#[derive(Default)]
struct HeadSlot {
    answer: Option<Result<HttpResponseData, HttpException>>,
    /// An answer was given (the first counts).
    given: bool,
    waker: Option<Waker>,
}

impl HeadSlot {
    fn answer(slot: &Mutex<HeadSlot>, answer: Result<HttpResponseData, HttpException>) -> bool {
        let waker = {
            let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
            if s.given {
                return false;
            }
            s.given = true;
            s.answer = Some(answer);
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
        true
    }
}

/// One exchange of the core layer's, as it goes.
struct Exchange {
    slot: Arc<Mutex<HeadSlot>>,
    cancel: CancelToken,
    upload: Option<ProgressListener>,
    url: Url,
    request_time: SystemTime,
    /// The body's pipe: its reader handed over with the head.
    writer: Option<ByteWriter>,
    reader: Option<ByteReadChannel>,
    headed: bool,
}

impl HttpExchange for Exchange {
    fn on_upload(&mut self, sent: u64, total: Option<u64>) {
        if let Some(l) = &self.upload {
            l(sent, total);
        }
    }

    fn on_head(&mut self, head: &HttpHead) -> bool {
        let mut headers = HeadersBuilder::new();
        for (name, value) in &head.headers {
            headers.append(name, value);
        }
        let final_url = Url::parse(&head.final_url).ok().filter(|u| *u != self.url);
        let data = HttpResponseData {
            status: HttpStatusCode::of_response(head.status, &head.reason),
            headers: headers.build(),
            version: HttpProtocolVersion::of_core(head.version),
            body: self.reader.take().unwrap_or_else(ByteReadChannel::empty),
            final_url,
            request_time: self.request_time,
        };
        self.headed = true;
        HeadSlot::answer(&self.slot, Ok(data))
    }

    fn on_data(&mut self, bytes: &[u8]) -> bool {
        match &self.writer {
            Some(w) => w.write_blocking(bytes),
            None => false,
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_cancelled() || (self.headed && self.writer.as_ref().is_none_or(ByteWriter::is_reader_gone))
    }
}

/// The exchange on its worker: the request handed to the core layer, its body read from where it is.
fn exchange(request: HttpRequestData, slot: Arc<Mutex<HeadSlot>>) {
    let (writer, reader) = ByteReadChannel::pipe();
    request.cancel.on_cancel(writer.stopper());
    let headers = request.wire_headers();
    let url = request.url.to_string();
    let mut x = Exchange {
        slot,
        cancel: request.cancel.clone(),
        upload: request.upload_listener(),
        url: request.url.clone(),
        request_time: SystemTime::now(),
        writer: Some(writer),
        reader: Some(reader),
        headed: false,
    };
    let mut core_request = core::HttpRequest::new(request.method.to_core(), &url);
    core_request.headers = &headers;
    core_request.https_only = request.https_only;
    core_request.follow_redirects = request.follow_redirects;
    core_request.max_redirects = request.max_redirects;
    core_request.connect_timeout = request.connect_timeout;
    core_request.socket_timeout = request.socket_timeout;
    core_request.request_timeout = request.request_timeout;
    let result = match &request.body {
        OutgoingContent::NoContent => core::http_execute(core_request, &mut x),
        OutgoingContent::ByteArray { bytes, .. } => {
            core_request.body = HttpRequestBody::Bytes(bytes);
            core::http_execute(core_request, &mut x)
        }
        OutgoingContent::Read { open, length, .. } => match open() {
            Ok(mut source) => {
                let mut read = |buf: &mut [u8]| source.read(buf);
                core_request.body = HttpRequestBody::Stream { length: *length, read: &mut read };
                core::http_execute(core_request, &mut x)
            }
            Err(e) => Err(core::HttpError::Body(format!("the request's body: {e}"))),
        },
        OutgoingContent::Channel { channel, length, .. } => {
            let taken = channel.lock().unwrap_or_else(|e| e.into_inner()).take();
            match taken {
                Some(mut source) => {
                    let mut read = |buf: &mut [u8]| source.read_blocking(buf);
                    core_request.body = HttpRequestBody::Stream { length: *length, read: &mut read };
                    core::http_execute(core_request, &mut x)
                }
                None => Err(core::HttpError::Body("a channel's body can be sent once only".into())),
            }
        }
    };
    let writer = x.writer.take();
    match result {
        Ok(()) => {
            if !x.headed {
                HeadSlot::answer(&x.slot, Err(HttpException::Io("the exchange ended without an answer".into())));
            }
            if let Some(w) = writer {
                w.close();
            }
        }
        Err(e) => {
            let e = HttpException::from(e);
            if !x.headed {
                HeadSlot::answer(&x.slot, Err(e));
            } else if let Some(w) = writer {
                w.fail(e);
            }
        }
    }
}
