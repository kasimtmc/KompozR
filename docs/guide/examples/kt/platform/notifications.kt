package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// Copies files as a long job: its progress in an ongoing notification (on Android a foreground service), with a
// Cancel button there. When it is done, a notification with two buttons; what the user presses comes back here.
@Kompozable
fun Copier(files: Int) {
    val notifications = LocalNotificationManager.current
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("Idle") }
    NotificationActionHandler { event ->
        status = if (event.isDefault()) "Opened" else "Pressed ${event.actionId}"
    }
    Column {
        Text(status)
        Button(onClick = {
            scope.launch {
                notifications.requestPermission()
                val job = notifications.startForegroundJob(1, Notification("Copying", "$files files"), cancelTitle = "Cancel") {
                    var i = 0
                    while (i < files && !isCancelled()) {
                        setProgress(i, files)
                        setMessage("File ${i + 1} of $files")
                        sleep(2) // (the copying of a file)
                        i++
                    }
                }
                status = "Copying"
                status = if (job.join() == ForegroundJobState.Completed) {
                    notifications.notify(2, Notification("Copied", "$files files",
                        actions = listOf(NotificationAction("open", "Open"), NotificationAction("undo", "Undo"))))
                    "Copied"
                } else "Cancelled"
            }
        }) { Text("Copy") }
    }
}
