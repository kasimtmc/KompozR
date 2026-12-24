//! (stage 20) The renderer's plug-in draw path: content a bitmap holds that a KompozR library draws on the GPU
//! ([`ImageBitmap::show_content`]: kompoz-video's decoded frames), without the core knowing what it is.
//!
//! A library registers a [`ContentDrawer`] for its content's type ([`register_content_drawer`]). When the renderer
//! draws a bitmap holding content of that type, it asks the drawer for the bitmap's texture, giving it a
//! [`ContentContext`]: the device, what the renderer draws for (SDR or an HDR display), the drawer's own state on this
//! renderer ([`ContentState`]: pipelines, uploaded planes, tables — told which bitmaps are gone at each frame's end),
//! the bitmap's kept texture (made once per version of the bitmap, read back when its pixels are read, as a bitmap
//! drawn into here is), passes run in order with the frame's others (ahead of the passes that draw the bitmap), and
//! whether the bitmap holds HDR content (the platform's cue to show the window in HDR: [`Renderer::hdr_content`]).
//! What the drawer's passes read is theirs to keep until the GPU is done ([`Device::keep_until_done`]). A bitmap
//! holding content no drawer is registered for draws nothing.
//!
//! The drawer's shaders are its library's own, compiled into that crate by `cargo xtask shaders` and its pipelines
//! made on its state (see [`shaders`](crate::shaders)' "A library's own shaders"): an app without the library carries
//! none of them.

use super::{Pass, Renderer, VideoTarget};
use crate::device::{Device, Format, Texture, TextureId, TextureUsage};
use kompoz_graphics::ImageBitmap;
use kompoz_graphics::colorimetry::HdrMetadata;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, RwLock};

/// What a bitmap's content is: anything a plug-in draws ([`ImageBitmap::show_content`]).
pub type Content = Arc<dyn Any + Send + Sync>;

/// Draws content of one type into a bitmap's texture (see the [module](self)'s documentation).
pub trait ContentDrawer: Send + Sync + 'static {
    /// The texture of `cx`'s bitmap holding `content` (of the type the drawer was registered for), as this renderer
    /// draws it now: the one it kept while it holds this version and is still right for the target, else made (by
    /// passes [`add_pass`](ContentContext::add_pass)ed now). None: nothing is drawn of it (its buffer can't be
    /// imported here).
    fn texture(&self, cx: &mut ContentContext<'_>, content: &Content) -> Option<TextureId>;
}

static DRAWERS: RwLock<Vec<(TypeId, &'static dyn ContentDrawer)>> = RwLock::new(Vec::new());

/// Registers `drawer` for content of type `T` (once: a second registration for `T` replaces the first). A library
/// registers its drawer before it shows content of its own (kompoz-video: as a frame is first shown).
pub fn register_content_drawer<T: Any>(drawer: &'static dyn ContentDrawer) {
    let mut drawers = DRAWERS.write().unwrap_or_else(|e| e.into_inner());
    let id = TypeId::of::<T>();
    drawers.retain(|(t, _)| *t != id);
    drawers.push((id, drawer));
}

/// Whether a drawer is registered for content of type `T`.
pub fn has_content_drawer<T: Any>() -> bool {
    drawer_for(TypeId::of::<T>()).is_some()
}

fn drawer_for(id: TypeId) -> Option<&'static dyn ContentDrawer> {
    DRAWERS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(t, _)| *t == id).map(|(_, d)| *d)
}

/// A drawer's state on one renderer (its device's objects): made on first use ([`ContentContext::state`]), told at
/// each frame's end which bitmaps are gone.
pub trait ContentState: Any {
    /// Bitmaps gone (those `alive` says no of, by id): what was kept for them goes, textures through `retire` (freed
    /// once the GPU is done with them).
    fn forget(&mut self, alive: &dyn Fn(u64) -> bool, retire: &mut dyn FnMut(Texture));
    /// As `Any`, to be found by type.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// A pass of a plug-in's: run in order with the frame's others, on the device, into its target.
pub(super) struct CustomPass(pub(super) Box<dyn FnOnce(&mut dyn Device)>);

impl fmt::Debug for CustomPass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CustomPass")
    }
}

/// The plug-ins' states on a renderer.
#[derive(Default)]
pub(super) struct ContentStates {
    states: HashMap<TypeId, Box<dyn ContentState>>,
}

impl fmt::Debug for ContentStates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentStates({})", self.states.len())
    }
}

/// What a [`ContentDrawer`] draws with (see the [module](self)'s documentation).
pub struct ContentContext<'a> {
    renderer: &'a mut Renderer,
    bitmap: &'a ImageBitmap,
    version: u64,
}

impl ContentContext<'_> {
    /// The renderer's device.
    pub fn device(&mut self) -> &mut dyn Device {
        self.renderer.device.as_mut()
    }

    /// The bitmap drawn.
    pub fn bitmap(&self) -> &ImageBitmap {
        self.bitmap
    }

    /// The bitmap's version (its content's: a new one each time it is shown new content).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// What the renderer draws for (SDR, or an HDR display's color space and luminances).
    pub fn target(&self) -> VideoTarget {
        self.renderer.hdr.target
    }

    /// A 1×1 white texture (what a pass binds where it reads nothing).
    pub fn white(&self) -> TextureId {
        self.renderer.white.id()
    }

    /// The drawer's state of type `S` on this renderer, made the first time.
    pub fn state<S: ContentState + Default>(&mut self) -> &mut S {
        let states = &mut self.renderer.content.states;
        let state = states.entry(TypeId::of::<S>()).or_insert_with(|| Box::new(S::default()));
        state.as_any_mut().downcast_mut::<S>().expect("a content state of its own type")
    }

    /// Says whether the bitmap holds HDR content (its metadata, if any) or not.
    pub fn set_hdr(&mut self, hdr: Option<Option<HdrMetadata>>) {
        match hdr {
            Some(metadata) => self.renderer.hdr.hdr_bitmaps.insert(self.bitmap.id(), metadata),
            None => self.renderer.hdr.hdr_bitmaps.remove(&self.bitmap.id()),
        };
    }

    /// The bitmap's kept texture (one [`keep_texture`](ContentContext::keep_texture) gave) if it is of the bitmap's
    /// size and of `format`, and the version it was made of.
    pub fn kept_texture(&self, format: Format) -> Option<(TextureId, u64)> {
        let (w, h) = (self.bitmap.width(), self.bitmap.height());
        self.renderer
            .images
            .textures
            .get(&self.bitmap.id())
            .filter(|t| {
                t.kept
                    && !t.mipmapped
                    && t.texture.width() == w
                    && t.texture.height() == h
                    && t.texture.format() == format
            })
            .map(|t| (t.texture.id(), t.version))
    }

    /// The texture the bitmap is drawn with from now on, of its size and `format` (a render target, sampled): the
    /// kept one where it fits ([`kept_texture`](ContentContext::kept_texture)), else a new one in its place; kept as
    /// holding this version. None where the device can't make it.
    pub fn keep_texture(&mut self, format: Format) -> Option<TextureId> {
        let version = self.version;
        if let Some((id, _)) = self.kept_texture(format) {
            if let Some(t) = self.renderer.images.textures.get_mut(&self.bitmap.id()) {
                t.version = version;
            }
            return Some(id);
        }
        let (w, h) = (self.bitmap.width(), self.bitmap.height());
        let texture =
            self.renderer.device.create_texture(w, h, format, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)?;
        let id = texture.id();
        let entry = super::image::ImageTexture {
            texture,
            token: self.bitmap.downgrade(),
            mipmapped: false,
            version,
            kept: true,
            colors: None,
        };
        if let Some(before) = self.renderer.images.textures.insert(self.bitmap.id(), entry) {
            self.renderer.images.retired.push(before.texture);
        }
        Some(id)
    }

    /// The bitmap's texture copied from the page's element `source` (a handle of the web glue's table: a
    /// `<video>`), on the GPU, as this version (into half floats where `hdr`: what is past SDR white kept): see
    /// [`Device::copy_external_image`]. None where the device can't copy from the page, or the source has no frame
    /// yet (and it had none before).
    pub fn copy_external_image(&mut self, source: u32, hdr: bool) -> Option<TextureId> {
        self.renderer.external_texture(self.bitmap, source, self.version, hdr)
    }

    /// `texture` freed once the GPU is done with what was recorded so far.
    pub fn retire(&mut self, texture: Texture) {
        self.renderer.images.retired.push(texture);
    }

    /// A pass into `target` the frame runs in order with its others (ahead of those that draw the bitmap from here
    /// on): `run` records it on the device (begin a pass of its target, draw, end it).
    pub fn add_pass(&mut self, target: TextureId, run: Box<dyn FnOnce(&mut dyn Device)>) {
        let r = &mut *self.renderer;
        let mut pass = Pass::new(target, None);
        pass.custom = Some(CustomPass(run));
        r.order.push(r.passes.len());
        r.passes.push(pass);
    }
}

impl Renderer {
    /// The texture of a bitmap holding a plug-in's `content` (see the module's documentation): its drawer's, none
    /// without one.
    pub(super) fn content_texture(&mut self, image: &ImageBitmap, content: Content, version: u64) -> Option<TextureId> {
        let Some(drawer) = drawer_for((*content).type_id()) else {
            self.hdr.hdr_bitmaps.remove(&image.id());
            return None;
        };
        let mut cx = ContentContext { renderer: self, bitmap: image, version };
        drawer.texture(&mut cx, &content)
    }

    /// Bitmaps gone: what the plug-ins kept for them goes, as does their HDR content.
    pub(super) fn forget_content(&mut self) {
        let textures = &self.images.textures;
        self.hdr.hdr_bitmaps.retain(|id, _| textures.contains_key(id));
        let alive = |id: u64| textures.contains_key(&id);
        let retired = &mut self.images.retired;
        for state in self.content.states.values_mut() {
            state.forget(&alive, &mut |t| retired.push(t));
        }
    }
}
