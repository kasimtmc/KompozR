//! Animated pictures in AsyncImage and the painters (coil-gif's part), and the memory cache's keys: a local file's
//! changes, `memory_cache_key`, loads given up.

#![allow(non_snake_case)]

use kompoz_coil::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::display_list::DisplayList;
use kompoz_ui::platform::{ImageRequestSize, PlatformCallbacks};
use kompoz_ui::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The colors of [`gif`]'s frames: red, green, blue, white.
const COLORS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];

/// A 4 by 2 GIF, each frame one color, shown for its hundredths of a second; `loops`: its NETSCAPE2.0 count.
fn gif(frames: &[(u8, u16)], loops: Option<u16>) -> Vec<u8> {
    let mut b = b"GIF89a\x04\0\x02\0\x91\0\0".to_vec();
    b.extend(COLORS.concat());
    if let Some(loops) = loops {
        b.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01");
        b.extend(loops.to_le_bytes());
        b.push(0);
    }
    for &(color, hundredths) in frames {
        b.extend([0x21, 0xF9, 4, 4]);
        b.extend(hundredths.to_le_bytes());
        b.extend([0, 0, 0x2C, 0, 0, 0, 0, 4, 0, 2, 0, 0, 2]);
        // (3-bit codes, the table cleared before each pixel)
        let codes: Vec<u32> = (0..8).flat_map(|_| [4, color as u32]).chain([5]).collect();
        let mut bytes = vec![0u8; (codes.len() * 3).div_ceil(8)];
        for (bit, set) in codes.iter().flat_map(|c| (0..3).map(move |i| c >> i & 1)).enumerate() {
            bytes[bit / 8] |= (set as u8) << (bit % 8);
        }
        b.push(bytes.len() as u8);
        b.extend(bytes);
        b.push(0);
    }
    b.push(0x3B);
    b
}

/// Red for 100 ms, green for 200, blue for 50.
const THREE: [(u8, u16); 3] = [(0, 10), (1, 20), (2, 5)];

/// A screen drawn as an app draws it, through one display list: what nothing asked to be drawn again is kept.
struct Screen {
    rule: KompozTestRule,
    list: RefCell<DisplayList>,
    shown: Cell<Option<[u8; 3]>>,
    /// How many draws changed what is shown.
    draws: Cell<usize>,
}

/// What was shown, and for how long (ms).
type Seen = Vec<(Option<[u8; 3]>, i64)>;

impl Screen {
    /// `content` in a viewport of `viewport` px, composed with the clock already the test's: the rule's own frames
    /// (its clock advancing on its own while it waits for the picture's load on a worker thread, as many as that
    /// takes in real time, and its keep check drawing) would start the animation at a time of the machine's speed.
    /// It starts at the test's first draw.
    fn new(content: impl Content + 'static, viewport: IntSize) -> Screen {
        let rule = KompozTestRule::empty_with_viewport(viewport);
        rule.main_clock().set_auto_advance(false);
        rule.set_keep_check(false); // (it draws each frame, as a hidden window is not)
        rule.set_content(content);
        Screen { rule, list: RefCell::new(DisplayList::new()), shown: Cell::new(None), draws: Cell::new(0) }
    }

    /// The color of the last picture drawn.
    fn draw(&self) -> Option<[u8; 3]> {
        let mut list = self.list.borrow_mut();
        list.begin(Size::new(100.0, 100.0));
        self.rule.host().draw(&mut *list);
        if list.end().is_some() {
            let mut canvas = RecordingCanvas::new();
            list.replay(&mut canvas, None);
            self.shown.set(canvas.drawn_images.last().map(|i| i.pixels()[..3].try_into().unwrap()));
            self.draws.set(self.draws.get() + 1);
        }
        self.shown.get()
    }

    /// What is due run, and the workers' work ended.
    fn settle(&self) {
        let start = std::time::Instant::now();
        loop {
            self.rule.main_clock().run_current();
            if kompoz_coroutines::background_work_in_flight() == 0 {
                break;
            }
            assert!(start.elapsed().as_secs() < 20, "the workers don't end");
            std::thread::yield_now();
        }
        self.rule.main_clock().run_current();
    }

    /// Frames for `millis`, each drawn if it has to be.
    fn run(&self, millis: i64) -> Seen {
        let clock = || self.rule.main_clock().current_time();
        let end = clock() + millis;
        let mut seen = Seen::new();
        while clock() < end {
            self.settle();
            let before = clock();
            self.rule.main_clock().advance_time_by_frame();
            let shown = self.draw();
            match seen.last_mut() {
                Some((last, time)) if *last == shown => *time += clock() - before,
                _ => seen.push((shown, clock() - before)),
            }
        }
        self.settle();
        seen
    }

    /// Whether nothing is waited for: no timer, no frame.
    fn is_still(&self) -> bool {
        self.rule.host().next_deadline().is_none() && !self.rule.host().has_pending_work()
    }
}

/// Which of [`COLORS`] were shown, one after another.
fn colors(seen: &Seen) -> Vec<usize> {
    seen.iter().filter_map(|(c, _)| COLORS.iter().position(|k| Some(*k) == *c)).collect()
}

fn builder(bytes: Vec<u8>) -> ImageRequestBuilder {
    ImageRequest::Builder(&PlatformContext::default()).data(bytes)
}

/// `request` in an AsyncImage of 40 by 20 under a box `above` high, in a column that scrolls by `scroll`; `composed`
/// counts its compositions.
fn scrolling(request: ImageRequest, above: i32, scroll: &ScrollState, composed: &Rc<Cell<usize>>) -> Screen {
    let (scroll, composed) = (scroll.clone(), composed.clone());
    Screen::new(
        kompozable_lambda!(move || {
            let (request, composed) = (request.clone(), composed.clone());
            Column(
                modifier = Modifier.height(100.dp()).vertical_scroll(&scroll),
                content = move || {
                    composed.set(composed.get() + 1);
                    Box(Modifier.size_wh(10.dp(), above.dp()));
                    AsyncImage(request.clone(), None, modifier = Modifier.size_wh(40.dp(), 20.dp()));
                    Box(Modifier.size_wh(10.dp(), 300.dp()));
                },
            );
        }),
        IntSize::new(100, 100),
    )
}

fn screen(request: ImageRequest) -> Screen {
    scrolling(request, 0, &ScrollState::new(0), &Rc::default())
}

/// Each frame for its time, as many times as the file says, the last one staying; no composition for a frame, no draw
/// but a new one's, and nothing left to wait for at its end.
fn frames_are_shown_for_their_time() {
    clear_image_cache();
    let composed: Rc<Cell<usize>> = Rc::default();
    let events: Rc<RefCell<Vec<&str>>> = Rc::default();
    let (start, end) = (events.clone(), events.clone());
    let request = builder(gif(&THREE, Some(1)))
        .on_animation_start(move || start.borrow_mut().push("start"))
        .on_animation_end(move || end.borrow_mut().push("end"))
        .build();
    let s = scrolling(request, 0, &ScrollState::new(0), &composed);
    s.run(50);
    assert_eq!((s.draw(), events.borrow().clone()), (Some(COLORS[0]), vec!["start"]));
    let (before, draws) = (composed.get(), s.draws.get());
    // (Started by the first draw, run(50)'s first frame at 16 ms: played twice, 350 ms each time, it ends at 716 ms;
    // this ends at 704, in the last blue.)
    let seen = s.run(640);
    assert_eq!(colors(&seen), [0, 1, 2, 0, 1, 2], "{seen:?}");
    for ((_, time), expected) in seen[1..5].iter().zip([200, 50, 100, 200]) {
        assert!((time - expected).abs() <= 17, "{seen:?}");
    }
    assert_eq!(*events.borrow(), ["start"], "the last frame has its time too: {seen:?}");
    s.run(100);
    assert_eq!(*events.borrow(), ["start", "end"]);
    assert_eq!(colors(&s.run(1000)), [2]);
    assert_eq!((composed.get(), s.draws.get() - draws), (before, 5));
    assert!(s.is_still());
}

/// `repeat_count` in place of the file's count; a file without one is played once.
fn repeat_counts_are_the_requests_or_the_files() {
    let played = |loops: Option<u16>, count: Option<i32>| {
        clear_image_cache();
        let mut request = builder(gif(&[(0, 5), (1, 5)], loops));
        if let Some(count) = count {
            request = request.repeat_count(count);
        }
        colors(&screen(request.build()).run(1000)).iter().filter(|c| **c == 1).count()
    };
    assert_eq!((played(None, None), played(Some(2), None)), (1, 3));
    assert_eq!((played(Some(2), Some(0)), played(None, Some(1))), (1, 2));
    assert_eq!(played(Some(1), Some(ImageRequest::ENCODED_LOOP_COUNT)), 2);
    assert!(played(Some(0), None) >= 8 && played(None, Some(ImageRequest::REPEAT_INFINITE)) >= 8);
    assert!(std::panic::catch_unwind(|| builder(Vec::new()).repeat_count(-3)).is_err());
}

/// Out of view it doesn't start; scrolled away it waits with the next frame, without timers or draws, and goes on as
/// it comes back, not catching up.
fn it_stops_out_of_view() {
    clear_image_cache();
    let scroll = ScrollState::new(0);
    let started = Rc::new(Cell::new(0));
    let st = started.clone();
    let request = builder(gif(&THREE, Some(0))).on_animation_start(move || st.set(st.get() + 1)).build();
    let s = scrolling(request, 150, &scroll, &Rc::default());
    s.run(500);
    assert!(started.get() == 0 && s.is_still());
    scroll.dispatch_raw_delta(120.0);
    assert_eq!(colors(&s.run(48)), [0]);
    assert_eq!(started.get(), 1);
    assert_eq!(colors(&s.run(96)), [0, 1]);
    scroll.dispatch_raw_delta(-120.0);
    s.run(1000);
    let draws = s.draws.get();
    s.run(1000);
    assert!(s.draws.get() == draws && s.is_still());
    scroll.dispatch_raw_delta(120.0);
    // (the frame it waited with, for its whole time, then the next)
    let seen = s.run(140);
    assert_eq!(colors(&seen), [2, 0], "{seen:?}");
    assert_eq!(started.get(), 1);
}

/// A window that isn't drawn (hidden, the app in the background) stops it too: one frame waits, no timers.
fn it_stops_undrawn() {
    clear_image_cache();
    let s = screen(builder(gif(&THREE, Some(0))).build());
    s.run(50);
    for _ in 0..60 {
        s.settle();
        s.rule.main_clock().advance_time_by_frame();
    }
    assert_eq!(s.rule.host().next_deadline(), None, "at {}", s.rule.main_clock().current_time());
    assert_eq!(colors(&s.run(150)), [1]);
}

/// Only the first frame where the request, or its loader, says so; the cache keeps the two apart, and counts an
/// animated one's file.
fn a_still_one_shows_the_first_frame() {
    clear_image_cache();
    let file = gif(&THREE, Some(0));
    let s = screen(builder(file.clone()).allow_animation(false).build());
    assert_eq!(colors(&s.run(500)), [0]);
    assert!(s.is_still());
    assert_eq!(image_cache_size(), 4 * 2 * 4);
    assert!(colors(&screen(builder(file.clone()).build()).run(500)).len() > 3);
    assert!(image_cache_size() >= 2 * (4 * 2 * 4) + file.len());

    let s = Screen::new(
        kompozable_lambda!(move || {
            let loader = remember(|| ImageLoader::Builder(&PlatformContext::default()).allow_animation(false).build());
            let request = builder(file.clone()).build();
            Image(remember_async_image_painter_with(request, loader), None, modifier = Modifier.size(20.dp()));
        }),
        IntSize::new(400, 800),
    );
    assert_eq!(colors(&s.run(500)), [0]);
}

/// Two painters of one cached picture play by themselves, and its bitmap stays its first frame.
fn painters_of_one_picture_play_apart() {
    clear_image_cache();
    let request = builder(gif(&THREE, Some(0))).build();
    let first = screen(request.clone());
    first.run(200);
    assert_eq!(first.draw(), Some(COLORS[1]));
    let second = screen(request);
    assert_eq!(colors(&second.run(64)), [0]);
    assert_eq!(first.draw(), Some(COLORS[1]));
}

type StampedDone = std::boxed::Box<dyn FnOnce(Option<ImageBitmap>, Option<String>) + Send>;
type StampDone = std::boxed::Box<dyn FnOnce(Option<String>) + Send>;

/// The platform's loads and looks at files, kept for the test to answer.
#[derive(Default)]
struct Files {
    loads: RefCell<Vec<StampedDone>>,
    looks: RefCell<Vec<StampDone>>,
}

struct Platform(Rc<Files>);

impl PlatformCallbacks for Platform {
    fn load_image_stamped_async(&self, _: &str, _: ImageRequestSize, done: StampedDone) {
        self.0.loads.borrow_mut().push(done);
    }
    fn image_stamp_async(&self, _: &str, done: StampDone) {
        self.0.looks.borrow_mut().push(done);
    }
}

impl Files {
    /// The first load ended with an image `width` wide (0: none).
    fn load(&self, width: i32, stamp: Option<&str>) {
        let image = ImageBitmap::from_pixels(width, 10, vec![200; width as usize * 40]).filter(|_| width > 0);
        let done = self.loads.borrow_mut().remove(0);
        done(image, stamp.map(str::to_string));
    }
    fn look(&self, stamp: Option<&str>) {
        let done = self.looks.borrow_mut().remove(0);
        done(stamp.map(str::to_string));
    }
    /// How many loads and looks are to be answered.
    fn waiting(&self) -> (usize, usize) {
        (self.loads.borrow().len(), self.looks.borrow().len())
    }
}

/// An image of what `request` gives, where `show`; what it showed, in order: where it came from, and its width.
struct FileScreen {
    rule: KompozTestRule,
    files: Rc<Files>,
    show: MutableState<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl FileScreen {
    fn new(request: impl Fn() -> ImageRequest + 'static) -> FileScreen {
        clear_image_cache();
        let (show, log) = (mutable_state_of(false), Rc::new(RefCell::new(Vec::new())));
        let (sh, l) = (show.clone(), log.clone());
        let rule = KompozTestRule::new(kompozable_lambda!(move || {
            if !sh.get() {
                return;
            }
            let l = l.clone();
            let on_state: StateListener = Rc::new(move |s: &AsyncImagePainterState| {
                let width = s.painter().map_or(0.0, |p| p.intrinsic_size().width);
                l.borrow_mut().push(match s {
                    AsyncImagePainterState::Success { result, .. } => format!("{:?} {width}", result.data_source),
                    _ => "Error".into(),
                });
            });
            AsyncImage(
                request(),
                None,
                modifier = Modifier.size(10.dp()),
                on_success = Some(on_state.clone()),
                on_error = Some(on_state),
            );
        }));
        let files = Rc::new(Files::default());
        rule.host().set_callbacks(Rc::new(Platform(files.clone())));
        FileScreen { rule, files, show, log }
    }

    /// Shown anew, its log too.
    fn show_again(&self) {
        self.show.set(false);
        self.rule.wait_for_idle();
        self.log.borrow_mut().clear();
        self.show.set(true);
        self.rule.wait_for_idle();
    }

    #[track_caller]
    fn check(&self, waiting: (usize, usize), log: &[&str]) {
        self.rule.wait_for_idle();
        assert_eq!(self.files.waiting(), waiting);
        assert_eq!(*self.log.borrow(), log);
    }
}

fn file_request() -> ImageRequest {
    ImageRequest::Builder(&PlatformContext::default()).data("a.png").build()
}

/// A cached file's picture is shown at once and its file looked at after: unchanged, or not to be told, it stays;
/// changed, it is loaded again and takes the old one's place; unreadable then, the old one stays.
fn a_changed_file_is_loaded_again() {
    let s = FileScreen::new(file_request);
    s.show_again();
    s.files.load(30, Some("1"));
    s.check((0, 0), &["Disk 30"]);
    for same in [Some("1"), None] {
        s.show_again();
        s.check((0, 1), &["MemoryCache 30"]);
        s.files.look(same);
        s.check((0, 0), &["MemoryCache 30"]);
    }
    s.show_again();
    s.files.look(Some("2"));
    s.check((1, 0), &["MemoryCache 30"]);
    s.files.load(50, Some("2"));
    s.check((0, 0), &["MemoryCache 30", "Disk 50"]);
    s.show_again();
    s.files.look(Some("3"));
    s.check((1, 0), &["MemoryCache 50"]);
    s.files.load(0, None);
    s.check((0, 0), &["MemoryCache 50"]);
}

/// `memory_cache_key`: one picture whatever its data, its file not looked at; another key, another picture.
fn a_memory_cache_key_is_the_requests() {
    let wanted = Rc::new(Cell::new(("a.png", Some("k1"))));
    let w = wanted.clone();
    let s = FileScreen::new(move || {
        let (data, key) = w.get();
        ImageRequest::Builder(&PlatformContext::default()).data(data).memory_cache_key(key).build()
    });
    s.show_again();
    s.files.load(30, Some("1"));
    s.check((0, 0), &["Disk 30"]);
    wanted.set(("b.png", Some("k1")));
    s.show_again();
    s.check((0, 0), &["MemoryCache 30"]);
    wanted.set(("a.png", Some("k2")));
    s.show_again();
    s.files.load(40, Some("1"));
    s.check((0, 0), &["Disk 40"]);
    wanted.set(("a.png", None));
    s.show_again();
    s.check((1, 0), &[]);
}

/// A load given up before its end (scrolled away) doesn't keep the next request waiting.
fn a_load_given_up_is_done_again() {
    let s = FileScreen::new(file_request);
    s.show_again();
    s.check((1, 0), &[]);
    s.show_again();
    s.check((2, 0), &[]);
    s.files.load(20, None); // (nobody's)
    s.check((1, 0), &[]);
    s.files.load(30, None);
    s.check((0, 0), &["Disk 30"]);
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("frames_are_shown_for_their_time", frames_are_shown_for_their_time),
        ("repeat_counts_are_the_requests_or_the_files", repeat_counts_are_the_requests_or_the_files),
        ("it_stops_out_of_view", it_stops_out_of_view),
        ("it_stops_undrawn", it_stops_undrawn),
        ("a_still_one_shows_the_first_frame", a_still_one_shows_the_first_frame),
        ("painters_of_one_picture_play_apart", painters_of_one_picture_play_apart),
        ("a_changed_file_is_loaded_again", a_changed_file_is_loaded_again),
        ("a_memory_cache_key_is_the_requests", a_memory_cache_key_is_the_requests),
        ("a_load_given_up_is_done_again", a_load_given_up_is_done_again),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        if std::panic::catch_unwind(test).is_err() {
            failed.push(*name);
            println!("FAILED {name}");
        } else {
            println!("ok     {name}");
        }
    }
    println!("\n{} failed", failed.len());
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
