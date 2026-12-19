//! What the Windows platform and the KompozR libraries' Windows backends share: the Win32 helpers ([`sys`]), the
//! HTTP client, WinHTTP ([`http`]), Media Foundation started once ([`media_foundation`](mod@media_foundation)), and
//! the platform's hidden helper window with the libraries' hooks on its messages ([`helper`]).

pub mod helper;
pub mod http;
pub mod media_foundation;
pub mod sys;
