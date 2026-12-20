// (stage 18) A custom style scope, as Compose's StyleStateKeySample writes it: a scope of the crate's extending the
// style scope (lent, `&dyn MediaPlayerStyleScope`, made of the style scope by `object : StyleScope by this, …`), a
// fun interface of it deriving its function from `CustomStyle`, extensions of the scopes (their lambdas borrowing).
// (Compose's StyleStateKeySample, its module-scope declarations as the sample gives them)
interface MediaPlayerStyleScope : StyleScope

fun interface MediaPlayerStyle : CustomStyle<MediaPlayerStyleScope> {
    companion object : MediaPlayerStyle {
        override fun MediaPlayerStyleScope.applyStyle() {}
    }
}

fun MediaPlayerStyle.toStyle(): Style = Style {
    val scope = object : StyleScope by this, MediaPlayerStyleScope {}
    with(scope) { applyStyle() }
}

val playingStateKey = StyleStateKey(false)

fun MediaPlayerStyleScope.playerPlaying(block: () -> Unit) {
    state(playingStateKey, block)
}

@Kompozable
fun MediaPlayer(
    url: String,
    modifier: Modifier = Modifier,
    style: MediaPlayerStyle = MediaPlayerStyle,
    playing: Boolean = true,
) {
    val styleState = rememberUpdatedStyleState(null) { state -> state[playingStateKey] = playing }
    Box(modifier = modifier.styleable(styleState, style.toStyle())) {}
}

@Kompozable
fun StyleStateKeySample(playing: Boolean) {
    MediaPlayer(
        url = "https://example.com/media/video",
        modifier = Modifier.size(20.dp),
        playing = playing,
        style = {
            borderWidth(2.dp)
            borderColor(Color.Gray)
            // This only sets the border color to green when the media player is playing
            playerPlaying { borderColor(Color.Green) }
        },
    )
}

@Kompozable
fun Plain() {
    MediaPlayer(url = "", modifier = Modifier.size(20.dp).border(2.dp, Color.Blue))
}

fun StyleScope.red() { background(Color.Red) }
fun plainStyle(): Style = Style { red(); borderWidth(1.dp) }
