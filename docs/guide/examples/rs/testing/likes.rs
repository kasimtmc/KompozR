use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

#[kompozable]
pub fn Likes() {
    let likes = remember(|| mutable_state_of(0));
    Button(on_click = || likes.set(likes.get() + 1), content = || Text(format!("Likes: {}", likes.get())));
}

// A headless test: compose, find nodes by what they show, act on them, check what changed. `content` is the
// composable under test: this file's Likes, or the Kotlin one.
pub fn likes_are_counted(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Likes: 0").assert_exists();
    rule.on_node_with_text("Likes: 0").perform_click();
    rule.on_node_with_text("Likes: 1").assert_exists();
    // (what was drawn, without a GPU: the texts, colors and shapes of the frame)
    assert!(rule.draw().texts.contains(&"Likes: 1".to_string()));
}
