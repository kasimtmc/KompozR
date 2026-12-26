//! The stores on the web: a store's file is the page's `localStorage`'s value under the file's key (datastore.js);
//! the work runs on the UI thread there (the web's `Dispatchers.IO`: the coroutines' queue, no threads).

pub(crate) mod sys;
