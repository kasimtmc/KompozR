# This library's classes keep their names: the app's library finds them by name (FindClass) and calls their methods
# as it loads; kompoz-broadcast's module calls them too.
-keep class dev.kompozr.intent.** {
    *;
}
