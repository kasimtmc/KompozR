//! Android vector drawables read as Android's resources read them (Compose's XmlVectorParser.android.kt): the
//! reader of an animated vector's drawable, the same one CMP's `decodeToImageVector` reads with, where Android's
//! differs (tint, tintMode, miter limit, units, references, gradients' defaults); a vector's alpha never folded into
//! its paths.

use kompoz_graphics::vector::{ImageVector, VectorGroup, VectorNode, VectorPath, add_path_nodes, to_path};
use kompoz_graphics::{
    BlendMode, Brush, BrushKind, Color, Density, Dp, Matrix, Offset, Path, PathFillType, Rect, SolidColor, StrokeCap,
    StrokeJoin, TileMode,
};
use kompoz_resources::vector::element_to_android_image_vector;
use kompoz_resources::vector::xmldom::parse_xml;
use kompoz_resources::{VectorParseError, decode_to_image_vector};

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn o(x: f32, y: f32) -> Offset {
    Offset::new(x, y)
}

/// Each channel within a hundredth.
fn same(a: Color, b: Color) -> bool {
    near(a.red(), b.red(), 0.01)
        && near(a.green(), b.green(), 0.01)
        && near(a.blue(), b.blue(), 0.01)
        && near(a.alpha(), b.alpha(), 0.01)
}

fn solid(c: Color) -> Option<Brush> {
    Some(SolidColor(c))
}

/// A vector's path (in its groups too), with where its groups put it (in the viewport, by Compose's group matrices)
/// and the clips it is drawn inside (in viewport units, outermost first).
struct Placed {
    path: VectorPath,
    m: Matrix,
    clips: Vec<Path>,
}

impl Placed {
    /// Its path's points (the ends of its segments), placed.
    fn points(&self) -> Vec<Offset> {
        to_path(&self.path.path_data).commands().iter().filter_map(|c| c.end()).map(|p| self.m.map(p)).collect()
    }
    fn bbox(&self) -> Rect {
        let (mut x0, mut y0, mut x1, mut y1) = (1e9f32, 1e9f32, -1e9f32, -1e9f32);
        for p in self.points() {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        Rect::new(x0, y0, x1, y1)
    }
}

fn placed_in(g: &VectorGroup, outer: &Matrix, clips: &[Path], out: &mut Vec<Placed>) {
    let mut m = g.group_matrix();
    m.times_assign(outer); // (its own, then its parents')
    let mut inside = clips.to_vec();
    if !g.clip_path_data.is_empty() {
        let mut clip = to_path(&g.clip_path_data);
        clip.transform(&m);
        inside.push(clip);
    }
    for n in g {
        match n {
            VectorNode::Path(p) => out.push(Placed { path: p.clone(), m, clips: inside.clone() }),
            VectorNode::Group(child) => placed_in(child, &m, &inside, out),
        }
    }
}

fn placed(v: &ImageVector) -> Vec<Placed> {
    let mut out = Vec::new();
    placed_in(v.root(), &Matrix::new(), &[], &mut out);
    out
}

const TEST_DRAWABLE: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<!-- a test drawable -->
<vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt"
    android:width="48dp" android:height="40dp" android:viewportWidth="24" android:viewportHeight="20" android:autoMirrored="true">
    <path android:fillColor="#FF0000" android:pathData="M0,0h12v12h-12z"/>
    <group android:translateX="12" android:translateY="12">
        <path android:strokeColor="#800000FF" android:strokeWidth="2" android:strokeLineCap="round" android:strokeLineJoin="bevel"
              android:strokeAlpha="0.5" android:pathData="M0,0h6"/>
        <group android:rotation="90" android:pivotX="6" android:pivotY="6" android:scaleX="2">
            <path android:fillColor="#0F0" android:fillType="evenOdd" android:pathData="M6,0L6,6L8,6"/>
        </group>
    </group>
    <clip-path android:pathData="M0,0h24v24h-24z"/>
    <path android:pathData="M0,16h4" android:fillAlpha="0.25">
        <aapt:attr name="android:fillColor">
            <gradient android:startColor="#8FF0" android:endColor="#000000" android:type="linear"/>
        </aapt:attr>
    </path>
</vector>"##;

/// `xml`'s `<vector>` as Android's resources read it (what an animated vector's drawable is read by), its color
/// references by `colors`.
fn android_with(xml: &str, colors: &dyn Fn(&str) -> Option<Color>) -> Result<ImageVector, VectorParseError> {
    let root = parse_xml(xml)?;
    element_to_android_image_vector(&root, Density::new(1.0, 1.0), colors)
}

fn android(xml: &str) -> ImageVector {
    android_with(xml, &|_| None).unwrap_or_else(|e| panic!("{e}"))
}

/// As CMP's parser (painterResource's) reads it.
fn cmp(xml: &str) -> ImageVector {
    decode_to_image_vector(xml.as_bytes(), Density::new(1.0, 1.0)).unwrap_or_else(|e| panic!("{e}"))
}

fn error_of(xml: &str) -> String {
    match android_with(xml, &|_| None) {
        Ok(_) => panic!("read: {xml}"),
        Err(e) => e.to_string(),
    }
}

/// A vector of 24 x 24 with `attributes` and `body`.
fn vector(attributes: &str, body: &str) -> String {
    format!(
        r##"<vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt"
        android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24" {attributes}>{body}</vector>"##
    )
}

#[test]
fn vector_drawable_xml_becomes_an_image_vector() {
    let v = android(TEST_DRAWABLE);
    assert!(v.default_width() == Dp(48.0) && v.default_height() == Dp(40.0));
    assert!(v.viewport_width() == 24.0 && v.viewport_height() == 20.0 && v.auto_mirror());
    assert!(v.tint_color().is_unspecified() && v.tint_blend_mode() == BlendMode::SrcIn);
    // Its tree as the file has it: a path, a group (a path, a group in it), and the path after the clip-path in a
    // group of its own that clips it.
    let root = v.root();
    assert!(root.size() == 3 && root[0].path().is_some() && root[1].group().is_some() && root[2].group().is_some());
    let moved = root[1].group().unwrap();
    assert!(moved.translation_x == 12.0 && moved.translation_y == 12.0 && moved.size() == 2);
    let turn = moved[1].group().unwrap();
    assert!(turn.rotation == 90.0 && turn.pivot_x == 6.0 && turn.pivot_y == 6.0);
    assert!(turn.scale_x == 2.0 && turn.scale_y == 1.0);
    let clipping = root[2].group().unwrap();
    assert!(clipping.clip_path_data == add_path_nodes("M0,0h24v24h-24z") && clipping.size() == 1);
    let paths = placed(&v);
    assert_eq!(paths.len(), 4);
    // (a stroke's width 1 where it isn't given, as Compose reads it)
    let square = &paths[0].path;
    assert!(square.fill == solid(Color::hex(0xFF0000)) && square.stroke.is_none());
    assert!(square.path_data.len() == 5 && square.stroke_line_width == 1.0);
    // In its group; its stroke's color half transparent, its alpha half (kept apart, as Compose has them).
    let line = &paths[1].path;
    assert!(
        line.fill.is_none() && near(line.stroke.as_ref().unwrap().solid_color().unwrap().alpha(), 128.0 / 255.0, 0.01)
    );
    assert!(line.stroke_alpha == 0.5 && line.stroke_line_width == 2.0);
    assert!(line.stroke_line_cap == StrokeCap::Round && line.stroke_line_join == StrokeJoin::Bevel);
    // (Android's miter limit where it isn't given: 4; CMP's 1)
    assert_eq!(line.stroke_line_miter, 4.0);
    let at = paths[1].points();
    assert!(near(at[0].x, 12.0, 1e-4) && near(at[0].y, 12.0, 1e-4) && near(at[1].x, 18.0, 1e-4));
    // Turned a quarter clockwise about its pivot (and stretched along x first), inside the moved group.
    let turned = &paths[2].path;
    assert!(turned.fill == solid(Color::hex(0x00FF00)) && turned.path_fill_type == PathFillType::EvenOdd);
    let t = paths[2].points();
    assert!(near(t[0].x, 24.0, 1e-4) && near(t[0].y, 18.0, 1e-4) && near(t[1].x, 18.0, 1e-4));
    assert!(near(t[1].y, 18.0, 1e-4) && near(t[2].x, 18.0, 1e-4) && near(t[2].y, 22.0, 1e-4));
    // A gradient no longer than a point: its start color (#ARGB), with its own alpha; clipped.
    let faded = &paths[3].path;
    let gradient = faded.fill.as_ref().unwrap();
    assert!(matches!(gradient.kind(), BrushKind::LinearGradient(_)));
    assert!(gradient.color_at(Offset::Zero, Rect::Zero) == Color::from_argb(0x88FFFF00) && faded.fill_alpha == 0.25);
    let b = paths[3].bbox();
    assert!(
        paths[3].clips.len() == 1 && near(b.left, 0.0, 1e-4) && near(b.top, 16.0, 1e-4) && near(b.width(), 4.0, 1e-4)
    );
    // The same reader as CMP's: the same tree and paths, but for the miter limit's default and `#ARGB` (CMP's
    // parseColorValue makes it opaque).
    let c = cmp(TEST_DRAWABLE);
    let cp = placed(&c);
    assert_eq!(cp.len(), 4);
    for (a, b) in paths.iter().zip(&cp) {
        let mut a = a.path.clone();
        a.stroke_line_miter = b.path.stroke_line_miter;
        if a.name.is_empty() && a.fill_alpha == 0.25 {
            let cf = b.path.fill.as_ref().unwrap().color_at(Offset::Zero, Rect::Zero);
            assert_eq!(cf, Color::from_argb(0xFFFFFF00));
            a.fill = b.path.fill.clone();
        }
        assert!(a == b.path && b.path.stroke_line_miter == 1.0);
    }
    // Its tint and how (android:tint, android:tintMode), as Android's resources read them (CMP's parser doesn't).
    let tinted = |attributes: &str| {
        android(&vector(attributes, r##"<path android:fillColor="#000" android:pathData="M0,0h4v4z"/>"##))
    };
    let atop = tinted(r##"android:tint="#80FF0000" android:tintMode="src_atop""##);
    assert!(atop.tint_color() == Color::from_argb(0x80FF0000) && atop.tint_blend_mode() == BlendMode::SrcAtop);
    let blue = tinted(r##"android:tint="#00F""##);
    assert!(blue.tint_blend_mode() == BlendMode::SrcIn && blue.tint_color() == Color::hex(0x0000FF));
    let over = tinted(r#"android:tintMode="src_over""#);
    assert!(over.tint_blend_mode() == BlendMode::SrcOver && over.tint_color().is_unspecified());
    assert_eq!(tinted(r#"android:tintMode="multiply""#).tint_blend_mode(), BlendMode::Modulate);
    assert_eq!(tinted(r#"android:tintMode="screen""#).tint_blend_mode(), BlendMode::Screen);
    assert_eq!(tinted(r#"android:tintMode="add""#).tint_blend_mode(), BlendMode::Plus);
    assert_eq!(tinted(r#"android:tintMode="src_in""#).tint_blend_mode(), BlendMode::SrcIn);
    assert!(cmp(&vector(r##"android:tint="#00F""##, "")).tint_color().is_unspecified());
}

#[test]
fn the_vectors_alpha_isnt_folded_into_its_paths() {
    // Compose reads no `android:alpha` of a vector: its paths' alphas are their own.
    let v = android(&vector(
        r#"android:alpha="0.5""#,
        r##"<path android:fillColor="#F00" android:strokeColor="#00F" android:fillAlpha="0.8" android:pathData="M0,0h4v4z"/>"##,
    ));
    let p = v.root()[0].path().unwrap();
    assert!(p.fill_alpha == 0.8 && p.stroke_alpha == 1.0);
    assert!(p.fill == solid(Color::hex(0xFF0000)) && p.stroke == solid(Color::hex(0x0000FF)));
}

#[test]
fn sizes_in_androids_units() {
    let sized = |w: &str, density: f32| {
        let xml = format!(
            r#"<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="{w}" android:height="24dp"
            android:viewportWidth="24" android:viewportHeight="24"/>"#
        );
        element_to_android_image_vector(&parse_xml(&xml).unwrap(), Density::new(density, 1.0), &|_| None)
            .map(|v| v.default_width().value())
    };
    assert_eq!(sized("24dp", 2.0), Ok(24.0));
    assert_eq!(sized("24dip", 2.0), Ok(24.0));
    assert_eq!(sized("24sp", 2.0), Ok(24.0));
    assert_eq!(sized("48px", 2.0), Ok(24.0));
    assert!(near(sized("1in", 2.0).unwrap(), 160.0, 1e-3));
    assert!(near(sized("72pt", 1.0).unwrap(), 160.0, 1e-3));
    assert!(near(sized("25.4mm", 3.0).unwrap(), 160.0, 1e-3));
    assert!(sized("24", 1.0).is_err() && sized("24em", 1.0).is_err());
}

#[test]
fn vector_drawable_xml_that_cant_be_read_is_an_error() {
    for xml in ["", "<", "<vector", "<vector android:width=>", "<!-- <vector/>", "<<<>>>", "<vector><path/>"] {
        assert!(parse_xml(xml).is_err(), "{xml}");
    }
    // Android requires a viewport (Compose's XmlPullParserException).
    let no_viewport = r#"<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="24dp"
        android:height="24dp"/>"#;
    assert!(error_of(no_viewport).contains("XmlPullParserException: <VectorGraphic> tag requires viewportWidth > 0"));
    // Numbers and colors that aren't.
    assert!(
        error_of(&vector(r#"android:alpha="1""#, r#"<group android:rotation="x"/>"#)).contains("NumberFormatException")
    );
    assert!(
        error_of(&vector("", r##"<path android:fillColor="#GG0000" android:pathData="M0,0h1"/>"##))
            .contains("NumberFormatException")
    );
    // A reference the resources don't resolve.
    assert!(
        error_of(&vector("", r#"<path android:strokeColor="@color/ink" android:pathData="M0,0h1"/>"#))
            .contains("Invalid color value @color/ink")
    );
    // A radial gradient of no radius (Android's GradientColorInflaterCompat refuses it).
    let radial = vector(
        "",
        r##"<path android:pathData="M0,0h4v4h-4z"><aapt:attr name="android:fillColor">
        <gradient android:type="radial" android:startColor="#FF0000" android:endColor="#FFFFFF"/></aapt:attr></path>"##,
    );
    assert!(error_of(&radial).contains("'gradientRadius'"));
    // CMP's tile mode name isn't Android's.
    let repeated = vector(
        "",
        r##"<path android:pathData="M0,0h4v4h-4z"><aapt:attr name="android:fillColor">
        <gradient android:type="linear" android:tileMode="repeated" android:startColor="#FF0000" android:endColor="#FFFFFF"/></aapt:attr></path>"##,
    );
    assert!(error_of(&repeated).contains("unknown tileMode: repeated"));
}

#[test]
fn vector_drawable_color_references_resolve_through_what_the_caller_gives() {
    let xml = vector(
        r#"android:tint="?attr/colorControlNormal""#,
        r#"<path android:fillColor="@color/brand" android:strokeColor="@color/edge" android:pathData="M0,0h4v4z"/>"#,
    );
    let colors = |reference: &str| match reference {
        "@color/brand" => Some(Color::hex(0x3366CC)),
        "@color/edge" => Some(Color::hex(0x112233)),
        "?attr/colorControlNormal" => Some(Color::hex(0x00FF00)),
        _ => None,
    };
    let v = android_with(&xml, &colors).unwrap();
    let p = v.root()[0].path().unwrap();
    assert!(p.fill == solid(Color::hex(0x3366CC)) && p.stroke == solid(Color::hex(0x112233)));
    // A tint from the theme: none (Compose can't read theme attributes there).
    assert!(v.tint_color().is_unspecified());
    let tinted = vector(r#"android:tint="@color/brand""#, "");
    assert_eq!(android_with(&tinted, &colors).unwrap().tint_color(), Color::hex(0x3366CC));
    // Without them: an error, as CMP's parser has it.
    assert!(android_with(&xml, &|_| None).is_err());
    assert!(decode_to_image_vector(xml.as_bytes(), Density::new(1.0, 1.0)).is_err());
}

#[test]
fn vector_drawable_gradients_become_brushes() {
    let xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt"
    android:width="48dp" android:height="48dp" android:viewportWidth="24" android:viewportHeight="24">
    <path android:pathData="M0,0h24v24h-24z">
        <aapt:attr name="android:fillColor">
            <gradient android:startX="0" android:startY="0" android:endX="24" android:endY="0"
                      android:startColor="#FF0000" android:centerColor="#00FF00" android:endColor="#0000FF"/>
        </aapt:attr>
    </path>
    <group android:translateX="4" android:translateY="2">
        <path android:pathData="M0,0h8v8h-8z" android:strokeWidth="1">
            <aapt:attr name="android:strokeColor">
                <gradient android:type="radial" android:centerX="4" android:centerY="4" android:gradientRadius="4" android:tileMode="mirror">
                    <item android:offset="0" android:color="#FFFFFF"/>
                    <item android:offset="0.25" android:color="#FF0000"/>
                    <item android:offset="1" android:color="#000000"/>
                </gradient>
            </aapt:attr>
        </path>
    </group>
    <group android:scaleX="2" android:scaleY="2">
        <path android:pathData="M0,0h4v4h-4z">
            <aapt:attr name="android:fillColor">
                <gradient android:type="sweep" android:centerX="2" android:centerY="2" android:startColor="#FFFF00" android:endColor="#00FFFF"/>
            </aapt:attr>
        </path>
        <path android:pathData="M0,0h4v4h-4z">
            <aapt:attr name="android:fillColor">
                <gradient android:type="radial" android:centerX="2" android:centerY="2" android:gradientRadius="1" android:tileMode="repeat"
                          android:startColor="#000000" android:endColor="#FFFFFF"/>
            </aapt:attr>
        </path>
    </group>
</vector>"##;
    let v = android(xml);
    let paths = placed(&v);
    assert_eq!(paths.len(), 4);
    let viewport = Rect::new(0.0, 0.0, 24.0, 24.0);
    // Linear (Android's where no type is given): start, center and end colors from its start point to its end.
    let linear = paths[0].path.fill.as_ref().unwrap();
    assert!(matches!(linear.kind(), BrushKind::LinearGradient(_)));
    assert!(same(linear.color_at(o(0.0, 5.0), viewport), Color::hex(0xFF0000)));
    assert!(same(linear.color_at(o(12.0, 5.0), viewport), Color::hex(0x00FF00)));
    assert!(same(linear.color_at(o(24.0, 5.0), viewport), Color::hex(0x0000FF)));
    // Radial, stroking, of its items, back and forth past its radius; in its path's units.
    let ring = &paths[1].path;
    let radial = ring.stroke.as_ref().unwrap();
    assert!(ring.fill.is_none() && matches!(radial.kind(), BrushKind::RadialGradient(_)));
    assert_eq!(radial.tile_mode(), TileMode::Mirror);
    assert!(same(radial.color_at(o(4.0, 4.0), viewport), Color::White));
    assert!(same(radial.color_at(o(5.0, 4.0), viewport), Color::hex(0xFF0000)));
    assert!(same(radial.color_at(o(4.0, 8.0), viewport), Color::Black));
    assert!(same(radial.color_at(o(11.0, 4.0), viewport), Color::hex(0xFF0000)));
    assert!(near(paths[1].bbox().left, 4.0, 1e-4) && near(paths[1].bbox().top, 2.0, 1e-4));
    // Sweep, clockwise from 3 o'clock round its center: left of it, halfway.
    let sweep = paths[2].path.fill.as_ref().unwrap();
    assert!(matches!(sweep.kind(), BrushKind::SweepGradient(_)));
    assert!(same(sweep.color_at(o(4.0, 2.0), viewport), Color::hex(0xFFFF00)));
    assert!(same(sweep.color_at(o(0.0, 2.0), viewport), Color::new(0.5, 1.0, 0.5, 1.0)));
    // Repeated past its radius (Android's `repeat`).
    let rings = paths[3].path.fill.as_ref().unwrap();
    assert!(
        rings.tile_mode() == TileMode::Repeated
            && same(rings.color_at(o(2.5, 2.0), viewport), Color::new(0.5, 0.5, 0.5, 1.0))
    );
    assert!(near(paths[3].bbox().width(), 8.0, 1e-4)); // (its group scales it twice)
}

#[test]
fn clip_paths_clip_what_comes_after_them_and_paths_trim() {
    let xml = android(
        r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24">
        <group android:name="büyük" android:scaleX="2" android:scaleY="2">
            <clip-path android:name="kırp" android:pathData="M0,0h6v6h-6z"/>
            <path android:strokeColor="#000" android:strokeWidth="1" android:pathData="M1,1h2"/>
            <group android:translateX="1">
                <clip-path android:pathData="M0,0h2v2h-2z"/>
                <path android:fillColor="#000" android:pathData="M0,0h1v1h-1z"/>
            </group>
            <path android:fillColor="#000" android:pathData="M0,0h1v1h-1z"/>
        </group>
        <path android:fillColor="#000" android:pathData="M0,0h1v1h-1z"/>
    </vector>"##,
    );
    let xp = placed(&xml);
    assert_eq!(xp.len(), 4);
    let big = xml.root()[0].group().unwrap();
    assert!(big.name == "büyük" && big.size() == 1 && big[0].group().is_some_and(|g| g.name == "kırp"));
    assert!(xp[0].clips.len() == 1 && near(xp[0].clips[0].get_bounds().width(), 12.0, 1e-4));
    assert!(xp[1].clips.len() == 2 && near(xp[1].clips[1].get_bounds().left, 2.0, 1e-4));
    assert!(near(xp[1].clips[1].get_bounds().width(), 4.0, 1e-4));
    assert!(xp[2].clips.len() == 1 && xp[3].clips.is_empty() && near(xp[3].bbox().width(), 1.0, 1e-4));
    let trimmed = android(
        r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24">
        <path android:name="kısa" android:strokeColor="#000" android:strokeWidth="1" android:pathData="M0,0h4" android:trimPathStart="0.1"
              android:trimPathEnd="0.6" android:trimPathOffset="0.2"/>
    </vector>"##,
    );
    let p = trimmed.root()[0].path().unwrap();
    assert!(p.name == "kısa" && near(p.trim_path_start, 0.1, 0.01) && near(p.trim_path_end, 0.6, 0.01));
    assert!(near(p.trim_path_offset, 0.2, 0.01));
    let r = p.render_path().get_bounds();
    assert!(near(r.left, 1.2, 0.01) && near(r.right, 3.2, 0.01));
}
