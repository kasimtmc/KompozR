//! What the Windows platform and the KompozR libraries' Windows backends share: the Win32 helpers ([`sys`]), the
//! HTTP client, WinHTTP ([`http`]), and Media Foundation started once ([`media_foundation`](mod@media_foundation)).

pub mod http;
pub mod media_foundation;
pub mod sys;
