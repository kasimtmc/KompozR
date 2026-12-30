//! What the Windows platform and the KompozR libraries' Windows backends share: the Win32 helpers ([`sys`]), Media
//! Foundation started once (`media_foundation`, with the `media-foundation` feature: the camera's and the media
//! library's), and the platform's hidden helper window with the libraries' hooks on its messages ([`helper`]). (The
//! core HTTP layer's client, WinHTTP, is kompoz-net's.)

pub mod helper;
#[cfg(feature = "media-foundation")]
pub mod media_foundation;
pub mod sys;
