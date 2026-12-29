//! What the Windows platform and the KompozR libraries' Windows backends share: the Win32 helpers ([`sys`]), the
//! HTTP client, WinHTTP ([`http`]) and its WebSockets (`websocket`), Media Foundation started once (`media_foundation`, with the `media-foundation`
//! feature: the camera's and the media library's), and the platform's hidden helper window with the libraries' hooks on its messages ([`helper`]).

pub mod helper;
pub mod http;
#[cfg(feature = "media-foundation")]
pub mod media_foundation;
pub mod sys;
#[cfg(feature = "websocket")]
pub(crate) mod websocket;
