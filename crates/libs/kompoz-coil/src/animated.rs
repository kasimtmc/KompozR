//! The painter of animated pictures (what coil-gif's `AnimatedImageDecoder` and `MovieDrawable` are to Coil): GIFs and
//! WebPs played by the frame clock, each frame decoded on a worker thread as the one before it is shown.

use kompoz_coroutines::{CoroutineScope, CoroutineStart, Dispatcher, delay, with_background};
use kompoz_graphics::{
    ColorFilter, FilterQuality, ImageAnimation, ImageAnimationFrames, ImageBitmap, Rect, RgbaImage, Size,
};
use kompoz_runtime::{MutableState, mutable_confined_state_of_with_policy, never_equal_policy};
use kompoz_ui::draw::{AppliedPaint, BitmapPainter, DrawScope, Painter};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// What a request is told as its animation starts or ends
/// ([`ImageRequestBuilder::on_animation_start`](crate::ImageRequestBuilder::on_animation_start)); always equal to
/// another (a lambda made again each composition isn't another request, as Coil's compose layer takes it).
#[derive(Clone, Default)]
pub struct AnimationListener(pub Option<Rc<dyn Fn()>>);

impl PartialEq for AnimationListener {
    fn eq(&self, _: &AnimationListener) -> bool {
        true
    }
}

impl std::fmt::Debug for AnimationListener {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "AnimationListener({})", self.0.is_some())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Not drawn yet.
    New,
    /// The next frame being decoded, or waiting until it is due.
    Waiting,
    /// The next frame is due: shown by the next draw.
    Due,
    /// Its last frame stays.
    Ended,
}

struct Player {
    this: Weak<Player>,
    animation: ImageAnimation,
    /// The frame shown: the picture's bitmap, then one of its own, its pixels replaced.
    image: RefCell<ImageBitmap>,
    phase: Cell<Phase>,
    next: RefCell<Option<(RgbaImage, Duration)>>,
    frames: RefCell<Option<ImageAnimationFrames>>,
    /// How many times it is played again from its start (-1: forever).
    repeats: Cell<i32>,
    /// When the next frame is due, on the dispatcher's clock (ns).
    due: Cell<i64>,
    /// Read by the draw: set, the next frame is drawn.
    tick: MutableState<()>,
    scope: RefCell<Option<CoroutineScope>>,
    on_start: AnimationListener,
    on_end: AnimationListener,
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(scope) = self.scope.get_mut().take() {
            scope.cancel();
        }
    }
}

fn nanos(d: Duration) -> i64 {
    d.as_nanos() as i64
}

impl Player {
    /// It is drawn where it shows: the next frame if it is due, the one after it started. (What isn't drawn gets no
    /// further than the frame it waits with: scrolled away, its window hidden, the app in the background.)
    fn shown(&self) {
        let now = Dispatcher::main().now();
        match self.phase.get() {
            Phase::New => {
                self.due.set(now + nanos(self.animation.frame_duration(0)));
                self.tell(&self.on_start);
            }
            Phase::Due => {
                let Some((frame, duration)) = self.next.borrow_mut().take() else { return };
                self.show(frame);
                // (In time with the last one; from now on where it comes later than its own time, as after a pause.)
                let duration = nanos(duration);
                let due = self.due.get();
                self.due.set(if now - due < duration { due + duration } else { now + duration });
            }
            Phase::Waiting | Phase::Ended => return,
        }
        self.phase.set(Phase::Waiting);
        self.decode_next();
    }

    fn show(&self, frame: RgbaImage) {
        let RgbaImage { width, height, rgba } = frame;
        let colors = self.animation.colors();
        let mut image = self.image.borrow_mut();
        if image.animation().is_none() && (image.width(), image.height()) == (width, height) {
            image.replace_pixels_in(rgba, colors);
        } else if let Some(own) = ImageBitmap::from_pixels_in(width, height, rgba, colors) {
            *image = own; // (the picture's own bitmap, its first frame, stays as it is)
        }
    }

    fn launch(&self, coroutine: impl Future<Output = ()> + 'static, start: CoroutineStart) {
        let scope = self.scope.borrow_mut().get_or_insert_with(|| CoroutineScope::new(&Dispatcher::main())).clone();
        kompoz_runtime::named_args!(scope.launch(start = start, coroutine = coroutine));
    }

    /// `listener` called after the draw.
    fn tell(&self, listener: &AnimationListener) {
        if let Some(listener) = listener.0.clone() {
            self.launch(async move { listener() }, CoroutineStart::DEFAULT);
        }
    }

    fn decode_next(&self) {
        let this = self.this.clone();
        let frames = self.frames.borrow_mut().take();
        let animation = self.animation.clone();
        let again = self.repeats.get() != 0;
        let step = async move {
            let (frames, frame, restarted) = with_background(move || {
                let mut frames = frames.unwrap_or_else(|| {
                    let mut frames = animation.frames();
                    frames.skip_frame(); // (the first: shown already)
                    frames
                });
                let mut frame = frames.next_frame();
                let restarted = frame.is_none() && again && frames.restart();
                if restarted {
                    frame = frames.next_frame();
                }
                let duration = animation.frame_duration(frames.index());
                (frames, frame.map(|f| (f, duration)), restarted)
            })
            .await;
            let Some(due) = this.upgrade().map(|me| me.due.get()) else { return };
            let wait = due - Dispatcher::main().now();
            if wait > 0 {
                delay(Duration::from_nanos(wait as u64)).await;
            }
            let Some(me) = this.upgrade() else { return };
            if restarted && me.repeats.get() > 0 {
                me.repeats.set(me.repeats.get() - 1);
            }
            if frame.is_none() {
                me.phase.set(Phase::Ended);
                me.tell(&me.on_end);
                return;
            }
            *me.frames.borrow_mut() = Some(frames);
            *me.next.borrow_mut() = frame;
            me.phase.set(Phase::Due);
            me.tick.set(());
        };
        self.launch(step, CoroutineStart::UNDISPATCHED);
    }
}

/// A painter that plays an animated GIF or WebP: from when it is first drawn, its frames for as long as the file says (as
/// browsers show them), as many times as it or the request says, its last frame staying. A new frame is only drawn: no
/// recomposition, no layout. It stops where it isn't drawn (scrolled away, its window hidden, the app in the background)
/// and goes on from there. Two frames are in memory beside the one being made, however many it has.
pub struct AnimatedImagePainter {
    player: Rc<Player>,
    filter_quality: FilterQuality,
    size: Size,
    paint: AppliedPaint,
}

impl AnimatedImagePainter {
    /// `image`'s animation played `repeat_count` times more after the first (-1: forever; none: as its file says),
    /// `on_start` and `on_end` called as it starts and as it has ended; none for a bitmap without one.
    pub fn new(
        image: &ImageBitmap,
        filter_quality: FilterQuality,
        repeat_count: Option<i32>,
        on_start: AnimationListener,
        on_end: AnimationListener,
    ) -> Option<AnimatedImagePainter> {
        let animation = image.animation()?;
        let repeats = repeat_count.unwrap_or(animation.repeat_count());
        let player = Rc::new_cyclic(|this| Player {
            this: this.clone(),
            animation,
            image: RefCell::new(image.clone()),
            phase: Cell::new(Phase::New),
            next: RefCell::new(None),
            frames: RefCell::new(None),
            repeats: Cell::new(repeats),
            due: Cell::new(0),
            tick: mutable_confined_state_of_with_policy((), never_equal_policy()),
            scope: RefCell::new(None),
            on_start,
            on_end,
        });
        let size = Size::new(image.width() as f32, image.height() as f32);
        Some(AnimatedImagePainter { player, filter_quality, size, paint: AppliedPaint::default() })
    }

    /// Whether it is playing: started, and not at its end (Android's `Animatable.isRunning`).
    pub fn is_running(&self) -> bool {
        matches!(self.player.phase.get(), Phase::Waiting | Phase::Due)
    }
}

impl Painter for AnimatedImagePainter {
    fn is_picture(&self) -> bool {
        true
    }
    fn intrinsic_size(&self) -> Size {
        self.size
    }
    fn on_draw(&self, scope: &mut DrawScope<'_>) {
        self.player.tick.get(); // (read: the draw comes again as the next frame is due)
        let size = scope.size();
        let area = Rect::from_offset_size(scope.origin(), size);
        // (Asked each time: it is drawn again as it comes into view.)
        if !scope.context().quick_reject(area) {
            self.player.shown();
        }
        let image = self.player.image.borrow().clone();
        let (alpha, color_filter) = (self.paint.alpha(), self.paint.color_filter());
        BitmapPainter::with_quality(image, self.filter_quality).draw(scope, size, alpha, color_filter.as_ref());
    }
    fn apply_alpha(&self, alpha: f32) -> bool {
        self.paint.apply_alpha(alpha)
    }
    fn apply_color_filter(&self, color_filter: Option<ColorFilter>) -> bool {
        self.paint.apply_color_filter(color_filter)
    }
}
