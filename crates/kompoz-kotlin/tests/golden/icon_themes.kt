// (stage 20) Material's icons of the themes a feature of their own has: each used beside its feature's marker, once —
// `Icons.Outlined.Search` `icons-outlined`'s, an extended filled icon (`Alarm`, by `Icons.Default` too) `icons-filled`'s
// —; the core set's filled icons (`Add`, `AutoMirrored.Filled.ArrowBack`) only the `icons` library's (`Icons`'). No
// marker for names that only look like icons: Kotlin's `List` (a core icon's name too), a parameter `Search`.
@Kompozable
fun IconThemes(Search: String) {
    val items = List(3) { it }
    Column {
        Icon(Icons.Outlined.Search, contentDescription = Search)
        Icon(Icons.Outlined.Search, contentDescription = null)
        Icon(Icons.Rounded.Home, contentDescription = null)
        Icon(Icons.Sharp.Menu, contentDescription = null)
        Icon(Icons.TwoTone.Star, contentDescription = null)
        Icon(Icons.AutoMirrored.Outlined.ArrowBack, contentDescription = null)
        Icon(Icons.Filled.Add, contentDescription = null)
        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = null)
        Icon(Icons.Filled.Alarm, contentDescription = null)
        Icon(Icons.Default.Alarm, contentDescription = "${items.size}")
    }
}
