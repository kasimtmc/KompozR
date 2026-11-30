//! The C++ Kompoz's Markdown tests by name: the parser's CommonMark and GitHub blocks and inlines
//! (markdown_parser_reads_commonmark_and_github_blocks), the renderer's blocks, looks, semantics and links
//! (markdown_shows_blocks_and_opens_links); and mikepenz's API as an app writes it in Rust (colors, typography,
//! padding, a component of one's own, MarkdownBlocks inside one).

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_markdown::parser::*;
use kompoz_markdown::*;
use kompoz_material3::Text;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_text::FontFamily;
use kompoz_ui::input::PointerType;
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::semantics::{Role, SemanticsProperties};
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

/// A platform writing down the URIs it is asked to open.
#[derive(Default)]
struct Platform {
    opened: RefCell<Vec<String>>,
}

impl PlatformCallbacks for Platform {
    fn open_uri(&self, uri: &str) {
        self.opened.borrow_mut().push(uri.to_string());
    }
}

/// C++'s `tap`: down, a frame, up, a frame.
fn tap(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.advance_frame();
}

fn markdown_parser_reads_commonmark_and_github_blocks() {
    let blocks = parse(
        "# Başlık *eğik*\n\nBir **kalın** ve `kod` ve [bağ](https://kompoz.dev \"t\") ~~çizik~~\nikinci satır  \nsert\n\n\
         - bir\n- iki\n  - iç\n- [x] bitti\n\n1. a\n2. b\n\n> alıntı\n> devam\n\n```cpp\nint x;\n```\n\n---\n\n\
         | A | B |\n|:--|--:|\n| 1 | *2* |\n\nhttps://example.com/a. ve <https://x.y>\n\nAlt\n===\n",
    );
    assert_eq!(blocks.len(), 10, "{blocks:#?}");
    assert!(blocks[0].kind == BlockKind::Heading && blocks[0].level == 1);
    assert_eq!(plain_text(&blocks[0].inlines), "Başlık eğik");
    let p = &blocks[1].inlines;
    assert!(p.len() >= 9 && p[1].kind == InlineKind::Strong && p[3].kind == InlineKind::Code && p[3].text == "kod");
    assert!(p[5].kind == InlineKind::Link && p[5].url == "https://kompoz.dev" && p[5].title == "t");
    assert_eq!(plain_text(&p[5].children), "bağ");
    assert_eq!(p[7].kind, InlineKind::Strikethrough);
    assert!(p.iter().any(|n| n.kind == InlineKind::HardBreak) && p.iter().any(|n| n.kind == InlineKind::SoftBreak));
    let list = &blocks[2];
    assert!(list.kind == BlockKind::List && !list.ordered && list.tight && list.children.len() == 3);
    assert!(list.children[1].children.len() == 2 && list.children[1].children[1].kind == BlockKind::List);
    assert_eq!(list.children[2].checked, Some(true));
    assert_eq!(plain_text(&list.children[2].children[0].inlines), "bitti");
    assert!(blocks[3].kind == BlockKind::List && blocks[3].ordered && blocks[3].start == 1);
    assert_eq!(blocks[3].children.len(), 2);
    assert!(blocks[4].kind == BlockKind::BlockQuote && blocks[4].children.len() == 1);
    assert_eq!(plain_text(&blocks[4].children[0].inlines), "alıntı devam");
    assert!(blocks[5].kind == BlockKind::CodeBlock && blocks[5].info == "cpp" && blocks[5].literal == "int x;");
    assert_eq!(blocks[6].kind, BlockKind::ThematicBreak);
    assert!(blocks[7].kind == BlockKind::Table && blocks[7].rows.len() == 2);
    assert_eq!(blocks[7].aligns, [TableAlign::Left, TableAlign::Right]);
    assert_eq!(blocks[7].rows[1][1][0].kind, InlineKind::Emphasis);
    let links = &blocks[8].inlines;
    assert_eq!(links.len(), 3, "{links:#?}");
    assert!(links[0].kind == InlineKind::Link && links[0].url == "https://example.com/a");
    assert_eq!(links[1].text, ". ve ");
    assert_eq!(links[2].url, "https://x.y");
    assert!(blocks[9].kind == BlockKind::Heading && blocks[9].level == 1);
    // Emphasis rules: intraword _ is text, * nests, escapes and entities.
    let inl = parse_inlines("snake_case_name ***ikisi*** \\*değil\\* &amp; &#304;");
    assert_eq!(plain_text(&inl), "snake_case_name ikisi *değil* & İ");
    assert!(inl.len() == 3 && inl[1].kind == InlineKind::Emphasis && inl[1].children[0].kind == InlineKind::Strong);
}

fn markdown_shows_blocks_and_opens_links() {
    let doc = "# Başlık\n\nBir **kalın** söz ve [bağ](https://kompoz.dev).\n\n> alıntı\n\n- bir\n- iki\n  - iç\n\n1. a\n2. b\n\n\
               - [x] bitti\n- [ ] sırada\n\n```\nint x = 1;\n```\n\n---\n\n| Ad | Yaş |\n|:--|--:|\n| Ayşe | 34 |\n";
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            Markdown(doc, modifier = Modifier.fill_max_width().test_tag("md"));
        }),
        IntSize::new(500, 1200),
    );
    let platform = Rc::new(Platform::default());
    rule.host().set_callbacks(platform.clone());
    let drawn = rule.drawn_texts();
    let has = |t: &str| drawn.iter().any(|d| d == t);
    for t in ["Başlık", "alıntı", "•", "◦", "1.", "2.", "int x = 1;", "Ayşe", "34", "Ad", "Yaş", "bitti"] {
        assert!(has(t), "{t:?} not among {drawn:?}");
    }
    // The heading is larger than the text; the code block's text monospace; the heading a heading for screen readers.
    let canvas = rule.draw();
    let mut heading_size = 0.0;
    let mut text_size = 0.0;
    let mut mono = false;
    let mut code_x = -1.0;
    for (i, t) in canvas.texts.iter().enumerate() {
        match t.as_str() {
            "Başlık" => heading_size = canvas.text_styles[i].font_size,
            "alıntı" => text_size = canvas.text_styles[i].font_size,
            "int x = 1;" => {
                mono = canvas.text_styles[i].font_family == FontFamily::Monospace;
                code_x = canvas.baselines[i].x;
            }
            _ => {}
        }
    }
    assert!(heading_size > text_size + 10.0 && mono, "{heading_size} {text_size} {mono}");
    assert!(near(code_x, 16.0), "{code_x}"); // (the code block's padding: 16 dp all round)
    let nodes = rule.all_nodes(false);
    assert!(nodes.iter().any(|n| {
        let c = n.config();
        c.get(SemanticsProperties::Heading).is_some()
            && c.get(SemanticsProperties::Text).is_some_and(|t| t.iter().any(|t| t.text() == "Başlık"))
    }));
    // Two checkboxes, one checked; the link opened by the platform.
    let checkboxes = nodes.iter().filter(|n| n.config().get(SemanticsProperties::Role) == Some(Role::Checkbox)).count();
    assert_eq!(checkboxes, 2);
    let paragraph = rule.on_node_with_text("Bir kalın söz ve bağ.").fetch_semantics_node().bounds_in_root(); // (16 sp: 8 px a character)
    tap(&rule, Offset::new(paragraph.left + 17.0 * 8.0 + 8.0, paragraph.top + paragraph.height() / 2.0));
    rule.wait_for_idle();
    assert_eq!(*platform.opened.borrow(), ["https://kompoz.dev"]);
}

/// mikepenz's Markdown with the looks given and a component of one's own (C++ markdown_as_the_renderer_writes_it,
/// in Rust): the code fence drawn by it, a quote's blocks drawn by MarkdownBlocks inside one of one's own.
fn markdown_takes_looks_and_components() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(|| {
            let code: MarkdownComponent = Rc::new(|model: &MarkdownComponentModel| {
                kompozable_block!({
                    Text(format!("KOD {}", model.content.len()));
                })
            });
            let quote: MarkdownComponent = Rc::new(|model: &MarkdownComponentModel| {
                kompozable_block!({
                    Text("ALINTI");
                    MarkdownBlocks(model);
                })
            });
            Markdown(
                "# Kompoz\nBir **kalın** söz ve `kod`.\n\n- [x] bitti\n\n> içeride\n\n```kotlin\nval x = 1\n```",
                colors = markdown_color(link_text = Color::new(1.0, 0.0, 0.0, 1.0)),
                padding = markdown_padding(block = Dp(4.0)),
                components = markdown_components(code_fence = Some(code), block_quote = Some(quote)),
                modifier = Modifier.fill_max_width(),
            );
        }),
        IntSize::new(500, 800),
    );
    let drawn = rule.drawn_texts();
    assert_eq!(drawn.iter().filter(|t| *t == "Kompoz").count(), 1);
    assert_eq!(drawn.iter().filter(|t| *t == "bitti").count(), 1);
    assert!(drawn.iter().any(|t| t.starts_with("KOD ")), "{drawn:?}");
    assert!(drawn.iter().any(|t| t == "ALINTI") && drawn.iter().any(|t| t == "içeride"), "{drawn:?}");
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("markdown_parser_reads_commonmark_and_github_blocks", markdown_parser_reads_commonmark_and_github_blocks),
        ("markdown_shows_blocks_and_opens_links", markdown_shows_blocks_and_opens_links),
        ("markdown_takes_looks_and_components", markdown_takes_looks_and_components),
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
