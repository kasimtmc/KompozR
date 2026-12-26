//! Bulleted lists (Compose's Bullet, withBulletList, withBulletListItem, addBullet, pushBullet; Android's
//! CustomBulletSpan draws them): what the builders annotate, the room a bullet takes when its paragraph's indent
//! leaves too little, where a bullet is drawn and with what, `<ul>`/`<li>` from HTML. Laid out over the fake
//! backend (half an em a code point), 10 px text at a density of 1.

use kompoz_graphics::*;
use kompoz_runtime::named_args;
use kompoz_text::*;
use std::rc::Rc;
use std::sync::Arc;

fn lay(text: AnnotatedString, width: i32) -> TextLayoutResult {
    let m = TextMeasurer::new(Rc::new(FakeFontFamilyResolver::new()), Density::new(1.0, 1.0), LayoutDirection::Ltr, 8);
    m.measure_with(
        text,
        TextStyle { font_size: 10.0.sp(), text_direction: TextDirection::Content, ..TextStyle::Default },
        TextOverflow::Clip,
        true,
        DefaultMaxLines,
        Vec::new(),
        Constraints::new(0, width, 0, Constraints::Infinity),
        LayoutDirection::Ltr,
        m.default_density(),
        m.default_font_family_resolver().clone(),
        false,
    )
}

/// The bullets a layout draws: their outlines' bounds, paints and draw styles.
fn bullets(r: &TextLayoutResult) -> Vec<(Rect, TextPaint, DrawStyle)> {
    r.multi_paragraph
        .paint_ops(&TextPaintStyle::default())
        .into_iter()
        .filter_map(|op| match op {
            TextPaintOp::Bullet { outline, paint, draw_style } => Some((outline.bounds(), paint, draw_style)),
            _ => None,
        })
        .collect()
}

fn indents(a: &AnnotatedString) -> Vec<(usize, usize, TextUnit)> {
    a.paragraph_styles().iter().map(|p| (p.start, p.end, p.item.text_indent.unwrap().first_line)).collect()
}

fn bullet_ranges(a: &AnnotatedString) -> Vec<(usize, usize, Bullet)> {
    a.annotations()
        .iter()
        .filter_map(|r| match &r.item {
            Annotation::Bullet(b) => Some((r.start, r.end, (**b).clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn the_default_bullet_is_compose_s() {
    let d = Bullet::Default();
    assert_eq!(d.width, 0.25.em());
    assert_eq!(d.height, 0.25.em());
    assert_eq!(d.padding, 0.25.em());
    assert_eq!(Bullet::DefaultIndentation, 1.0.em());
    assert!(d.brush.is_none() && d.alpha.is_nan() && d.draw_style == DrawStyle::Fill);
    // A bullet equals itself (Compose's identity check first), a copy with something else replaced doesn't.
    assert_eq!(d, Bullet::Default());
    let square = named_args!(Bullet::Default().copy(shape = Arc::new(RectangleShape)));
    assert_ne!(square, d);
    assert!(format!("{d:?}").starts_with("Bullet(shape="));
}

/// Compose's AnnotatedStringWithBulletListSample: a list's paragraph indented by 1 em, each item a paragraph of
/// that indent with the list's bullet; a list inside another indented by both.
#[test]
fn bullet_lists_annotate_as_compose_s_builder() {
    let a = build_annotated_string(|b| {
        b.append("Not a bullet item");
        b.with_bullet_list(|list| {
            list.with_bullet_list_item(|b| b.append("Item 1"));
            list.with_bullet_list(|nested| {
                nested.with_bullet_list_item(|b| b.append("Nested item 2"));
            });
            list.with_bullet_list_item(|b| b.append("Item 3"));
        });
    });
    assert_eq!(a.text(), "Not a bullet itemItem 1Nested item 2Item 3");
    let (i1, n2, i3) = (17, 23, 36);
    assert_eq!(
        indents(&a),
        vec![
            (i1, a.len(), 1.0.em()),
            (i1, n2, 1.0.em()),
            (n2, i3, 2.0.em()),
            (n2, i3, 2.0.em()),
            (i3, a.len(), 1.0.em()),
        ]
    );
    let bullets = bullet_ranges(&a);
    assert_eq!(bullets.iter().map(|b| (b.0, b.1)).collect::<Vec<_>>(), vec![(i1, n2), (n2, i3), (i3, a.len())]);
    assert!(bullets.iter().all(|b| b.2 == Bullet::Default()));
}

/// Compose's AnnotatedStringWithBulletListCustomBulletSample: each list's bullet for its items, an item's own
/// over its list's; sp indentations add up as em ones do.
#[test]
fn lists_and_items_choose_their_bullets() {
    let square = named_args!(Bullet::Default().copy(shape = Arc::new(RectangleShape)));
    assert_eq!(square, Bullet { shape: Arc::new(RectangleShape), ..Bullet::Default() });
    let stroked =
        Bullet { draw_style: DrawStyle::Stroke(Stroke { width: 2.0, ..Stroke::default() }), ..square.clone() };
    let gray = Bullet { brush: Some(Brush::from(Color::LightGray)), ..square.clone() };
    let a = build_annotated_string(|b| {
        named_args!(b.with_bullet_list(
            indentation = 10.0.sp(),
            bullet = square.clone(),
            block = |list| {
                list.with_bullet_list_item(|b| b.append("1"));
                named_args!(list.with_bullet_list(
                    indentation = 15.0.sp(),
                    bullet = stroked.clone(),
                    block = |nested| {
                        nested.with_bullet_list_item(|b| b.append("2"));
                        named_args!(
                            nested.with_bullet_list_item(bullet = Some(gray.clone()), block = |b| b.append("3"))
                        );
                    }
                ));
            }
        ));
    });
    let bullets = bullet_ranges(&a);
    assert_eq!(bullets.iter().map(|b| b.2.clone()).collect::<Vec<_>>(), vec![square, stroked, gray]);
    assert_eq!(indents(&a).iter().map(|i| i.2).collect::<Vec<_>>(), [10.0, 10.0, 25.0, 25.0, 25.0].map(|v| v.sp()));
    // An item outside any list: the default bullet and indentation.
    let lone = build_annotated_string(|b| {
        b.with_bullet_list(|list| list.with_bullet_list_item(|b| b.append("x")));
    });
    assert_eq!(bullet_ranges(&lone)[0].2, Bullet::Default());
}

#[test]
#[should_panic(expected = "Indentation unit types of nested bullet lists must match")]
fn nested_lists_of_other_units_panic() {
    build_annotated_string(|b| {
        named_args!(b.with_bullet_list(
            indentation = 10.0.sp(),
            block = |list| {
                named_args!(list.with_bullet_list(indentation = 1.0.em(), block = |_| {}));
            }
        ));
    });
}

#[test]
fn add_and_push_bullet() {
    let mut b = AnnotatedStringBuilder::new();
    b.append("a\n");
    b.add_bullet_indented(Bullet::Default(), 2.0.em(), 2, 3);
    b.push_bullet(Bullet::Default());
    b.append("b");
    b.pop();
    b.add_bullet(Bullet::Default(), 0, 1);
    let a = b.to_annotated_string();
    assert_eq!(indents(&a), vec![(2, 3, 2.0.em())]);
    assert_eq!(bullet_ranges(&a).iter().map(|b| (b.0, b.1)).collect::<Vec<_>>(), vec![(2, 3), (2, 3), (0, 1)]);
}

/// A list item at 10 px: indented 10 px, the bullet (2.5 px) its padding (2.5 px) before the text, centred on the
/// line; drawn once, on the item's first line.
#[test]
fn bullets_are_drawn_before_their_indented_text() {
    let a = build_annotated_string(|b| {
        b.append("intro");
        b.with_bullet_list(|list| {
            list.with_bullet_list_item(|b| b.append("aaaa bbbb cccc"));
            list.with_bullet_list_item(|b| b.append("dd"));
        });
    });
    // 60 px: the first item takes two lines (10 px of indent and 50 of text).
    let r = lay(a, 60);
    assert_eq!(r.line_count(), 4);
    assert_eq!(r.get_line_left(1), 10.0);
    assert_eq!(r.get_line_left(2), 10.0);
    let drawn = bullets(&r);
    assert_eq!(drawn.len(), 2);
    for (k, line) in [(0, 1), (1, 3)] {
        let (rect, paint, style) = &drawn[k];
        let middle = (r.get_line_top(line) + r.get_line_bottom(line)) / 2.0;
        assert_eq!(*rect, Rect::new(5.0, middle - 1.25, 7.5, middle + 1.25));
        assert_eq!(*paint, TextPaint::Color(Color::Black));
        assert_eq!(*style, DrawStyle::Fill);
    }
}

/// A bullet whose paragraph has no indent for it: the room it and its padding take added to its paragraph's
/// lines, the bullet at the paragraph's edge; a bullet not starting a line isn't drawn, but its room is still
/// added to its paragraph (as a leading margin span's on Android).
#[test]
fn a_bullet_without_room_makes_its_own() {
    let mut b = AnnotatedStringBuilder::new();
    b.append("first\nsecond line\nthird");
    b.add_bullet(Bullet::Default(), 6, 17);
    b.add_bullet(Bullet::Default(), 2, 4);
    let r = lay(b.to_annotated_string(), 1000);
    assert_eq!(r.line_count(), 3);
    assert_eq!(r.get_line_left(0), 5.0);
    assert_eq!(r.get_line_left(1), 5.0);
    assert_eq!(r.get_line_left(2), 0.0);
    let drawn = bullets(&r);
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].0.left, 0.0);
    // The intrinsic width counts it.
    assert_eq!(r.multi_paragraph.max_intrinsic_width(), 5.0 + 11.0 * 5.0);
}

/// In a right-to-left paragraph the bullet goes on the right, mirrored.
#[test]
fn right_to_left_bullets_go_on_the_right() {
    let a = build_annotated_string(|b| {
        b.with_bullet_list(|list| {
            list.with_bullet_list_item(|b| b.append("שלום"));
        });
    });
    // (30 px wide: its text, 20 px, and its indent)
    let r = lay(a, 100);
    assert_eq!(r.size.width, 30);
    let drawn = bullets(&r);
    assert_eq!(drawn.len(), 1);
    assert_eq!((drawn[0].0.left, drawn[0].0.right), (30.0 - 5.0 - 2.5, 30.0 - 5.0));
}

/// A bullet's own brush and alpha; a stroke draw style passed on.
#[test]
fn bullets_paint_with_their_brush_and_alpha() {
    let half = Bullet { alpha: 0.5, ..Bullet::Default() };
    let red = Bullet {
        brush: Some(Brush::from(Color::Red)),
        draw_style: DrawStyle::Stroke(Stroke { width: 1.0, ..Stroke::default() }),
        ..Bullet::Default()
    };
    let gradient =
        Brush::linear_gradient(&[Color::Red, Color::Blue], Offset::Zero, Offset::new(10.0, 0.0), TileMode::Clamp);
    let shaded = Bullet { brush: Some(gradient.clone()), alpha: 0.25, ..Bullet::Default() };
    let a = build_annotated_string(|b| {
        b.with_bullet_list(|list| {
            named_args!(list.with_bullet_list_item(bullet = Some(half.clone()), block = |b| b.append("a")));
            named_args!(list.with_bullet_list_item(bullet = Some(red.clone()), block = |b| b.append("b")));
            named_args!(list.with_bullet_list_item(bullet = Some(shaded.clone()), block = |b| b.append("c")));
        });
    });
    let drawn = bullets(&lay(a, 100));
    assert_eq!(drawn[0].1, TextPaint::Color(Color::new(0.0, 0.0, 0.0, 128.0 / 255.0)));
    assert_eq!(drawn[1].1, TextPaint::Color(Color::Red));
    assert_eq!(drawn[1].2, DrawStyle::Stroke(Stroke { width: 1.0, ..Stroke::default() }));
    assert_eq!(drawn[2].1, TextPaint::Brush { brush: gradient, area: drawn[2].0, alpha: 0.25 });
}

/// `<ul>`/`<li>` as Compose's fromHtml: each item a paragraph with the default bullet, indented 1 em per list
/// around it, no bullet characters in the text; a nested list inside its item.
#[test]
fn html_lists_become_bullets() {
    let a =
        AnnotatedString::from_html("<p>önce</p><ul>\n  <li>elma</li>\n  <li>armut<ul><li>iç</li></ul></li>\n</ul>son");
    assert_eq!(a.text(), "önce\nelmaarmutiçson");
    let at = |s: &str| a.text().find(s).unwrap();
    let ranges = bullet_ranges(&a);
    assert_eq!(
        ranges.iter().map(|b| (b.0, b.1)).collect::<Vec<_>>(),
        vec![(at("elma"), at("armut")), (at("armut"), at("iç")), (at("iç"), at("son"))]
    );
    assert!(ranges.iter().all(|b| b.2 == Bullet::Default()));
    assert_eq!(
        indents(&a),
        vec![(at("elma"), at("armut"), 1.0.em()), (at("armut"), at("iç"), 1.0.em()), (at("iç"), at("son"), 2.0.em())]
    );
}
