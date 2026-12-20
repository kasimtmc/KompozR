@Kompozable
fun C(first: Int, scrolling: Boolean, status: String) {
    SmoothText {
        Text("Shown: $first${if (scrolling) " · scrolling" else ""}")
        SmoothText(transition = TextTransitionDefaults.crossfade()) {
            Text(status, modifier = Modifier.animateContentHeight(alignment = Alignment.Bottom))
        }
        SmoothText(TextTransitionDefaults.none()) { Text("At once") }
    }
    val transition = TextTransition(sizeAnimationSpec = TextTransitionDefaults.sizeAnimationSpec(), fadeAnimationSpec = null)
}
