//! A provider's tokens or credentials as they are cached (Ktor's `AuthTokenHolder`): loaded once and kept until
//! cleared; a load or a refresh runs once while every caller that comes meanwhile waits for it.

use crate::request::LocalBoxFuture;
use crate::sync::AsyncLock;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) type Loader<T> = Arc<dyn Fn() -> LocalBoxFuture<'static, Option<T>> + Send + Sync>;

pub(crate) struct AuthTokenHolder<T> {
    load: Loader<T>,
    value: Mutex<Option<T>>,
    turn: AsyncLock,
}

impl<T: Clone + Send + 'static> AuthTokenHolder<T> {
    pub(crate) fn new(load: Loader<T>) -> AuthTokenHolder<T> {
        AuthTokenHolder { load, value: Mutex::new(None), turn: AsyncLock::default() }
    }

    fn value(&self) -> MutexGuard<'_, Option<T>> {
        self.value.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What is cached now, without loading or waiting (what a refresh's own request sends).
    pub(crate) fn cached(&self) -> Option<T> {
        self.value().clone()
    }

    /// The cached value, else the loader's (once for every caller meanwhile; none isn't cached: the next asks again).
    pub(crate) async fn load_token(&self) -> Option<T> {
        if let Some(v) = self.cached() {
            return Some(v);
        }
        let _turn = self.turn.lock().await;
        if let Some(v) = self.cached() {
            return Some(v);
        }
        let v = (self.load)().await;
        if let Some(v) = &v {
            *self.value() = Some(v.clone());
        }
        v
    }

    /// `block`'s value cached in place of the old (Ktor's `setToken`): run after any load or refresh running now.
    pub(crate) async fn set_token(&self, block: impl Future<Output = Option<T>>) -> Option<T> {
        let _turn = self.turn.lock().await;
        let v = block.await;
        *self.value() = v.clone();
        v
    }

    /// The loader's value cached in place of the old (a refresh that asks again).
    pub(crate) async fn reload(&self) -> Option<T> {
        let load = self.load.clone();
        self.set_token(async move { load().await }).await
    }

    /// The cached value dropped: the next request loads again (Ktor's `clearToken`).
    pub(crate) fn clear_token(&self) {
        *self.value() = None;
    }
}
