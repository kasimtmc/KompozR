//! The media session on the web: the browser's `navigator.mediaSession` (`session`). Its JavaScript is `session.js`
//! beside this file — a part of the page's glue, which the page loads as the library is linked (`cargo xtask web`:
//! the crate's `package.metadata.kompoz.web`); the browser's actions come back as `mediasession` records
//! (kompoz_platform::backend::web's hooks).

mod session;
mod sys;

pub use session::{Shown, act, shown};

/// The platform starts on the web: the browser's session the platform's, its records handed to it.
pub(crate) fn start() {
    session::install();
    kompoz_platform::backend::web::on_record("mediasession", |fields| {
        let Some(action) = fields.first() else { return };
        let value = fields.get(1).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        session::record(action, value);
    });
}
