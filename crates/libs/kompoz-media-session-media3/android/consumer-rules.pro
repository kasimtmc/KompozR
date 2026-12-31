# KompozR's media session classes and their native methods keep their names: the app's library finds them by name
# (FindClass) and registers their natives (RegisterNatives) as it loads.
-keep class dev.kompozr.media.session.media3.** {
    native <methods>;
    *;
}
