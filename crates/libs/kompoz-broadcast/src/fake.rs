//! A test's broadcasts: the receivers registered as a list, broadcasts sent to them as Android sends them.

use crate::intent::{Intent, IntentFilterData};
use crate::receiver::{BroadcastResult, PlatformBroadcastReceivers, deliver_broadcast};
use kompoz_lifecycle::Bundle;
use std::sync::{Arc, Mutex, MutexGuard};

/// A receiver's registration as a [`FakeBroadcasts`] holds it.
#[derive(Clone, PartialEq, Debug)]
pub struct FakeRegistration {
    /// The receiver's id ([`BroadcastReceiver::id`](crate::BroadcastReceiver::id)).
    pub id: u64,
    pub filter: IntentFilterData,
    pub broadcast_permission: Option<String>,
    pub flags: i32,
}

/// Broadcasts a test sends (the process's backend while it is set: [`set_broadcast_receivers_backend`]
/// (crate::set_broadcast_receivers_backend)): what is registered ([`registered`](Self::registered)), and broadcasts
/// sent to the receivers the way Android sends another app's — to those whose filter takes the intent, which are
/// exported, and whose permission the sender holds; an ordered one from the highest priority down, each receiver
/// given the result the one before left, until one aborts it. Delivered on the calling thread (the UI thread, where
/// the receivers were registered), before the call returns.
#[derive(Default)]
pub struct FakeBroadcasts {
    registered: Mutex<Vec<FakeRegistration>>,
}

impl FakeBroadcasts {
    pub fn new() -> Arc<FakeBroadcasts> {
        Arc::new(FakeBroadcasts::default())
    }

    fn lock(&self) -> MutexGuard<'_, Vec<FakeRegistration>> {
        self.registered.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The registrations now, in their order (a receiver registered for two filters twice).
    pub fn registered(&self) -> Vec<FakeRegistration> {
        self.lock().clone()
    }

    /// The registrations that would get `intent` from a sender holding `sender_permissions`, in the order an ordered
    /// broadcast reaches them.
    fn receivers_of(&self, intent: &Intent, sender_permissions: &[&str]) -> Vec<u64> {
        let data = intent.to_data();
        let mut found: Vec<(i32, usize, u64)> = self
            .lock()
            .iter()
            .enumerate()
            .filter(|(_, r)| r.filter.matches(&data))
            .filter(|(_, r)| r.flags & crate::ContextCompat::RECEIVER_NOT_EXPORTED == 0)
            .filter(|(_, r)| r.broadcast_permission.as_deref().is_none_or(|p| sender_permissions.contains(&p)))
            .map(|(k, r)| (r.filter.priority, k, r.id))
            .collect();
        found.sort_by_key(|&(priority, k, _)| (-(priority as i64), k));
        let mut ids: Vec<u64> = Vec::new();
        for (_, _, id) in found {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// Sends `intent` as a plain broadcast from another app holding `sender_permissions`: how many receivers got it.
    pub fn send_broadcast(&self, intent: &Intent, sender_permissions: &[&str]) -> usize {
        self.receivers_of(intent, sender_permissions)
            .into_iter()
            .filter(|&id| deliver_broadcast(id, intent, BroadcastResult::default(), false, false).is_some())
            .count()
    }

    /// Sends `intent` as an ordered broadcast from another app holding `sender_permissions` (Android's
    /// `sendOrderedBroadcast` with a result receiver), its result `initial_code`, `initial_data` and `initial_extras`
    /// to start with: the result after the last receiver (or the one that aborted it).
    pub fn send_ordered_broadcast(
        &self,
        intent: &Intent,
        sender_permissions: &[&str],
        initial_code: i32,
        initial_data: Option<String>,
        initial_extras: Option<Bundle>,
    ) -> BroadcastResult {
        let mut result =
            BroadcastResult { code: initial_code, data: initial_data, extras: initial_extras, aborted: false };
        for id in self.receivers_of(intent, sender_permissions) {
            if let Some(after) = deliver_broadcast(id, intent, result.clone(), true, false) {
                result = after;
                if result.aborted {
                    break;
                }
            }
        }
        result
    }
}

impl PlatformBroadcastReceivers for FakeBroadcasts {
    fn register(
        &self,
        id: u64,
        filter: &IntentFilterData,
        broadcast_permission: Option<&str>,
        flags: i32,
    ) -> Option<Intent> {
        self.lock().push(FakeRegistration {
            id,
            filter: filter.clone(),
            broadcast_permission: broadcast_permission.map(str::to_string),
            flags,
        });
        None
    }

    fn unregister(&self, id: u64) {
        self.lock().retain(|r| r.id != id);
    }
}
