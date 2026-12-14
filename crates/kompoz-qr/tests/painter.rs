//! qrose's painter round trip: codes drawn in qrose's shapes, brushes, logos and backgrounds, read back by kompoz-qr's
//! own decoder from the picture the painter draws.

use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{Color, Density, ImageBitmap, ImageBitmapConfig, LayoutDirection, Size};
use kompoz_qr::*;
use kompoz_runtime::kt::Random;
use kompoz_runtime::named_args;
use kompoz_ui::draw::{Canvas, ColorPainter, DrawScope, Painter};
use std::rc::Rc;

mod raster;

/// `painter` drawn into a `side` × `side` picture.
fn picture(painter: &dyn Painter, side: i32) -> ImageBitmap {
    raster::install();
    let image = ImageBitmap::new(side, side, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb);
    {
        let mut canvas = Canvas::from_image(&image);
        let size = Size::new(side as f32, side as f32);
        let mut s = DrawScope::over_canvas(&mut canvas, size, LayoutDirection::Ltr, Density::new(1.0, 1.0));
        painter.draw(&mut s, size, 1.0, None);
    }
    image
}

fn reads_back(text: &str, options: QrOptions) -> QrScanResult {
    let painter = named_args!(QrCodePainter(text.to_string(), options = options));
    assert!(painter.error().is_none());
    let image = picture(&painter, 400);
    match decode_qr_code(&image) {
        Some(r) => r,
        None => panic!("{text:?} wasn't read back ({:?})", painter.options()),
    }
}

fn with(f: impl Fn(&mut QrOptionsBuilderScope)) -> QrOptions {
    let mut o = qr_options(f);
    o.quiet_zone = 4;
    o
}

#[test]
fn the_default_code_reads_back() {
    let r = reads_back("https://kompozr.dev/airlink?pair=4F2A", with(|_| {}));
    assert_eq!(r.text, "https://kompozr.dev/airlink?pair=4F2A");
    // (Auto is Low without a logo; the encoder raises it where the version has room)
    assert_ne!(r.error_correction, QrErrorCorrection::H);
    let p = named_args!(QrCodePainter("x".to_string(), options = QrOptions::default()));
    assert_eq!(p.intrinsic_size(), Size::new(210.0, 210.0));
}

#[test]
fn qroses_shapes_read_back() {
    let cases: [(&str, QrOptions); 10] = named_args!([
        (
            "circles",
            with(|o| {
                o.shapes(
                    block = |s| {
                        s.set_dark_pixel(QrPixelShape.circle(size = 0.9));
                        s.set_ball(QrBallShape.circle(size = 1.0));
                        s.set_frame(QrFrameShape.circle(size = 1.0));
                    },
                )
            }),
        ),
        (
            "round corners",
            with(|o| {
                o.shapes(
                    block = |s| {
                        s.set_dark_pixel(QrPixelShape.round_corners(radius = 0.5));
                        s.set_ball(QrBallShape.round_corners(0.3, bottom_left = false));
                        s.set_frame(QrFrameShape.round_corners(0.25, bottom_left = false));
                    },
                )
            }),
        ),
        ("vertical lines", with(|o| o.shapes(block = |s| s.set_dark_pixel(QrPixelShape.vertical_lines(width = 0.9))))),
        (
            "horizontal lines",
            with(|o| o.shapes(block = |s| s.set_dark_pixel(QrPixelShape.horizontal_lines(width = 0.9))))
        ),
        (
            "as pixels",
            with(|o| {
                o.shapes(
                    central_symmetry = false,
                    block = |s| {
                        s.set_ball(QrBallShape.as_pixel(QrPixelShape.round_corners(radius = 0.5)));
                        s.set_frame(QrFrameShape.as_pixel(QrPixelShape.round_corners(radius = 0.5)));
                    },
                )
            }),
        ),
        (
            "colors",
            with(|o| {
                o.colors(|c| {
                    c.set_dark(QrBrush.solid(Color::from_argb(0xFF1B_5E20)));
                    c.set_light(QrBrush.solid(Color::White));
                    c.set_ball(QrBrush.solid(Color::from_argb(0xFF00_3300)));
                    c.set_frame(QrBrush.solid(Color::from_argb(0xFF20_2020)));
                })
            }),
        ),
        (
            "random",
            with(|o| {
                o.colors(|c| {
                    let dark = vec![(1.0, Color::Black), (1.0, Color::from_argb(0xFF30_1060))];
                    c.set_dark(QrBrush.random(dark, random = Random(7)));
                })
            }),
        ),
        ("circle code", with(|o| o.shapes(block = |s| s.set_pattern(QrCodeShape.circle(padding = 1.1))))),
        ("four eyed", with(|o| o.set_four_eyed(true))),
        (
            "scaled",
            with(|o| {
                o.set_scale(0.8);
                o.set_error_correction_level(QrErrorCorrectionLevel::High);
            }),
        ),
    ]);
    for (name, options) in cases {
        let r = reads_back(name, options);
        assert_eq!(r.text, name);
    }
}

#[test]
fn a_logo_takes_its_place_and_raises_the_level() {
    let logo: Rc<dyn Painter> = Rc::new(ColorPainter(Color::from_argb(0xFFFF_E082)));
    for padding in [QrLogoPadding.Natural(0.1), QrLogoPadding.Accurate(0.1), QrLogoPadding::Empty] {
        let options = with(|o| {
            let logo = logo.clone();
            o.logo(move |l| {
                l.set_painter(Some(logo.clone()));
                l.set_size(0.2);
                l.set_padding(padding);
                l.set_shape(QrLogoShape.circle());
            })
        });
        assert_eq!(options.error_correction_level.fit(&options), QrErrorCorrectionLevel::MediumHigh);
        let r = reads_back("logo in the middle", options);
        assert!(matches!(r.error_correction, QrErrorCorrection::Q | QrErrorCorrection::H), "{padding:?}");
    }
}

#[test]
fn a_background_is_under_the_code() {
    let options = with(|o| {
        o.background(|b| b.set_fill(Some(Color::from_argb(0xFFFF_F8E1).into())));
    });
    let painter = named_args!(QrCodePainter("background".to_string(), options = options));
    let image = picture(&painter, 300);
    let px = image.pixels();
    // (a corner: the quiet zone over the fill)
    assert_eq!(&px[0..4], &[0xFF, 0xF8, 0xE1, 0xFF]);
    assert_eq!(decode_qr_code(&image).map(|r| r.text), Some("background".into()));
}

#[test]
fn equal_options_make_equal_painters() {
    let a = named_args!(QrCodePainter(
        "same".to_string(),
        options = with(|o| o.shapes(block = |s| s.set_dark_pixel(QrPixelShape.circle(size = 1.0))))
    ));
    let b = named_args!(QrCodePainter(
        "same".to_string(),
        options = with(|o| o.shapes(block = |s| s.set_dark_pixel(QrPixelShape.circle(size = 1.0))))
    ));
    let c = named_args!(QrCodePainter(
        "same".to_string(),
        options = with(|o| o.shapes(block = |s| s.set_dark_pixel(QrPixelShape.circle(size = 0.5))))
    ));
    assert!(a.painter_eq(&b) && !a.painter_eq(&c));
    let (x, y) = named_args!((QrCodeShape.circle(padding = 1.1), QrCodeShape.circle(padding = 1.1)));
    assert_eq!(x, y);
}

#[test]
fn too_much_text_draws_nothing() {
    let p = named_args!(QrCodePainter("9".repeat(8000), options = QrOptions::default()));
    assert!(p.error().is_some() && p.matrix().is_none());
    assert!(!p.intrinsic_size().is_specified());
}
