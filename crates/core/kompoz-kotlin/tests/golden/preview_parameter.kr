// (stage 17) Compose's @PreviewParameter: a preview's parameter whose values a provider gives, kompoz-preview's
// #[preview_parameter] on it (a user's class made by its constructor, an object as it is, the API's by Default).

data class User(val name: String)

class UserProvider : PreviewParameterProvider<User> {
    override val values = listOf(User("Ada"), User("Linus"), User("Grace"))
    override fun getDisplayName(index: Int): String? = if (index == 0) "First" else null
}

object Names : PreviewParameterProvider<String> {
    override val values: List<String> = listOf("a", "b")
}

@Preview(name = "Users")
@Kompozable
fun UserPreview(@PreviewParameter(UserProvider::class, limit = 2) user: User, label: String = "user") {
    Text(label + " " + user.name)
}

@PreviewLightDark
@Kompozable
fun NamePreview(@PreviewParameter(provider = Names::class) name: String) {
    Text(name)
}

@Preview
@Kompozable
fun LoremPreview(@PreviewParameter(LoremIpsum::class) text: String) {
    Text(text)
}

// Not a preview (two providers): the annotations as Kotlin's compiler takes them.
@Preview
@Kompozable
fun TwoProviders(@PreviewParameter(Names::class) a: String, @PreviewParameter(Names::class) b: String) {
    Text(a + b)
}
