# KompozR's FileKit class and its native methods keep their names: the app's library finds it by name (FindClass)
# and registers its natives (RegisterNatives) as it loads; its activity is started by its class.
-keep class dev.kompozr.filekit.KompozFiles {
    native <methods>;
    *;
}
