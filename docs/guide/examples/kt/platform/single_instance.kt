package guide.platform

import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// An editor that runs once: started again with files, it opens them in the window already there.
fun editorMain() = application(singleInstance = true) { Editor() }

// Its window.
@Kompozable
fun ApplicationScope.Editor() {
    Window(onCloseRequest = ::exitApplication, title = "Editor") { OpenedFiles() }
}

// The files of the later launches (each launch's arguments after the program's name).
@Kompozable
fun OpenedFiles() {
    val files = remember { mutableStateListOf<String>() }
    SecondInstanceHandler { launch ->
        files.addAll(launch.args.drop(1))
    }
    Column {
        for (file in files) Text("Opened: $file")
    }
}
