//! (stage 20) No stream's type taken in while the calling thread raises a pipeline's state.
//!
//! A bin that adds an element when its `typefind` finds the stream's type — urisourcebin its parsebin, parsebin its
//! demuxer — adds it from typefind's streaming thread, holding typefind's stream lock, and brings it to its own state
//! there (`gst_element_sync_state_with_parent`: the element's state lock). If the bin is changing state on another
//! thread at that moment, its walk over its children picks the new element up too: the element's state lock taken
//! there first, its activation pulls from typefind (`activate_src_mode(PULL)` pauses typefind's task: its stream
//! lock) — each thread waiting on the lock the other holds, the open stuck for good (seen as a 1-in-10 hang of a
//! test's open of a WAV under load: uridecodebin3's change to PAUSED against urisourcebin's `have-type`).
//!
//! A typefind of the pipeline that finds a type while a change up runs on another thread waits, before anything
//! hears of it (`have-type`'s emission hook: before the bins' handlers), for the change to return: no element is
//! then added while a bin walks its children for that thread, and the streaming thread adds and starts its elements
//! alone, as GStreamer has them. Waiting, it holds its stream lock: a change up never takes it (typefind's own pads
//! are pushed from it, nothing is linked after it yet), a change down would (it stops typefind's task) and holds
//! nothing up.

use super::*;
use std::sync::Weak;
use std::thread::ThreadId;

/// GLib's `GSignalEmissionHook`.
type EmissionHook = unsafe extern "C" fn(Ptr, c_uint, Ptr, Ptr) -> Gboolean;

/// The pipelines' gates (a pipeline by its address).
static GATES: Mutex<Vec<(usize, Weak<TypefindGate>)>> = Mutex::new(Vec::new());

/// The gate of a pipeline's typefinds: closed while a change of its state up runs.
pub(super) struct TypefindGate {
    pipeline: usize,
    /// The threads running a change up.
    changing: Mutex<Vec<ThreadId>>,
    opened: Condvar,
}

impl TypefindGate {
    /// `pipeline`'s gate (its typefinds' and those of the bins in it, wherever they were made).
    pub(super) fn new(lib: &'static Lib, pipeline: Ptr) -> Arc<TypefindGate> {
        hook_have_type(lib);
        let gate = Arc::new(TypefindGate {
            pipeline: pipeline as usize,
            changing: Mutex::new(Vec::new()),
            opened: Condvar::new(),
        });
        let mut gates = GATES.lock().unwrap_or_else(|e| e.into_inner());
        gates.retain(|(p, g)| g.strong_count() > 0 && *p != gate.pipeline);
        gates.push((gate.pipeline, Arc::downgrade(&gate)));
        gate
    }

    /// `change` (a change of the pipeline's state up) run with the gate closed: no typefind of the pipeline makes
    /// known the type it finds on another thread until it returns.
    pub(super) fn up<R>(&self, change: impl FnOnce() -> R) -> R {
        struct Closed<'a>(&'a TypefindGate, ThreadId);
        impl Drop for Closed<'_> {
            fn drop(&mut self) {
                let mut changing = self.0.changing();
                if let Some(i) = changing.iter().position(|t| *t == self.1) {
                    changing.swap_remove(i);
                }
                self.0.opened.notify_all();
            }
        }
        let me = std::thread::current().id();
        self.changing().push(me);
        let _closed = Closed(self, me);
        change()
    }

    fn changing(&self) -> MutexGuard<'_, Vec<ThreadId>> {
        self.changing.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Returns once no other thread runs a change up (the thread running one goes on: a type it finds itself).
    fn wait_open(&self) {
        let me = std::thread::current().id();
        let mut changing = self.changing();
        while changing.iter().any(|t| *t != me) {
            changing = self.opened.wait(changing).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Whether a change up runs.
    #[cfg(test)]
    fn closed(&self) -> bool {
        !self.changing().is_empty()
    }
}

impl Drop for TypefindGate {
    fn drop(&mut self) {
        GATES.lock().unwrap_or_else(|e| e.into_inner()).retain(|(_, g)| g.strong_count() > 0);
    }
}

/// `have-type`'s emission hook added (once): each typefind's type held at its pipeline's gate.
fn hook_have_type(lib: &'static Lib) {
    static HOOKED: OnceLock<()> = OnceLock::new();
    HOOKED.get_or_init(|| {
        let f = &lib.f;
        // SAFETY: a typefind made (its type registered: GStreamer loads it with its plugin) and freed; the hook a
        // function of no data, kept for the process.
        unsafe {
            let typefind = (f.gst_element_factory_make)(c"typefind".as_ptr(), std::ptr::null());
            if typefind.is_null() {
                return;
            }
            (f.gst_object_ref_sink)(typefind);
            (f.gst_object_unref)(typefind);
            let signal =
                (f.g_signal_lookup)(c"have-type".as_ptr(), (f.g_type_from_name)(c"GstTypeFindElement".as_ptr()));
            if signal != 0 {
                let hook: EmissionHook = on_have_type;
                (f.g_signal_add_emission_hook)(signal, 0, hook, std::ptr::null_mut(), std::ptr::null_mut());
            }
        }
    });
}

/// A typefind found its stream's type (on its streaming thread, before any handler): on once its pipeline's gate is
/// open.
unsafe extern "C" fn on_have_type(_: Ptr, _: c_uint, params: Ptr, _: Ptr) -> Gboolean {
    let Ok(lib) = lib() else { return 1 };
    let f = &lib.f;
    // SAFETY: the emission's first value is the typefind (alive while it runs); its ancestors got with a reference
    // of ours each, released here.
    let top = unsafe {
        let mut at = (f.gst_object_ref)((f.g_value_get_object)(params));
        loop {
            let parent = (f.gst_object_get_parent)(at);
            if parent.is_null() {
                break;
            }
            (f.gst_object_unref)(at);
            at = parent;
        }
        (f.gst_object_unref)(at);
        at as usize
    };
    let gate =
        GATES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(p, _)| *p == top).and_then(|(_, g)| g.upgrade());
    if let Some(gate) = gate {
        gate.wait_open();
    }
    // (kept: the next emission's)
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static FOUND: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn have_type(_: Ptr, _: c_uint, _: Ptr, _: Ptr) {
        FOUND.fetch_add(1, Ordering::SeqCst);
    }

    fn found_within(timeout: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout && FOUND.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
        FOUND.load(Ordering::SeqCst) > 0
    }

    /// A typefind reading in its own thread (pull mode, a file's) makes known nothing while a change up runs on
    /// another thread, and the type once it has returned; the gate reopens however the change ends.
    #[test]
    fn typefinds_wait_for_a_change_up() {
        let Ok(lib) = lib() else { return println!("skipped: no GStreamer") };
        let f = &lib.f;
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/media/sw-vp8.webm");
        let description = CString::new(format!("filesrc location={path} ! typefind name=tf ! fakesink")).unwrap();
        // SAFETY: a pipeline of its own, its typefind's signal heard, run, stopped and freed here.
        unsafe {
            let mut error = std::ptr::null_mut();
            let pipeline = (f.gst_parse_launch)(description.as_ptr(), &mut error);
            assert!(!pipeline.is_null(), "{}", take_error(f, error));
            (f.gst_object_ref_sink)(pipeline);
            let gate = TypefindGate::new(lib, pipeline);
            let tf = (f.gst_bin_get_by_name)(pipeline, c"tf".as_ptr());
            let found: unsafe extern "C" fn(Ptr, c_uint, Ptr, Ptr) = have_type;
            let (signal, found) = (c"have-type".as_ptr(), found as *const c_void);
            (f.g_signal_connect_data)(tf, signal, found, std::ptr::null_mut(), std::ptr::null_mut(), 0);
            let (seen_during, closed_during) = gate.up(|| {
                (f.gst_element_set_state)(pipeline, STATE_PAUSED);
                // (the typefind's thread has read the file's start: it waits)
                (found_within(Duration::from_millis(500)), gate.closed())
            });
            assert!(closed_during);
            assert!(!seen_during, "a type made known while a change up ran");
            assert!(!gate.closed());
            assert!(found_within(Duration::from_secs(10)), "the type made known once the change returned");
            (f.gst_element_set_state)(pipeline, STATE_NULL);
            (f.gst_object_unref)(tf);
            (f.gst_object_unref)(pipeline);
            // (a change that panics opens it too)
            let failing = std::panic::AssertUnwindSafe(|| gate.up(|| panic!("a change failing")));
            assert!(std::panic::catch_unwind(failing).is_err());
            assert!(!gate.closed());
        }
    }
}
