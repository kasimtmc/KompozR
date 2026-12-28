// (stage 19) The app's notifications and long jobs: LocalNotificationManager — a notification with two buttons, one
// whose progress is updated in place and then taken away, and a long job (Android's foreground service; a coroutine,
// its progress seen over time on the web too) with its Cancel button; what the user pressed comes back to
// NotificationActionHandler.

@Kompozable
fun NotificationsSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val notifications = LocalNotificationManager.current
    val scope = rememberCoroutineScope()
    var told by remember { mutableStateOf("Henüz bir şey yok") }
    var allowed by remember { mutableStateOf(notifications.areNotificationsEnabled()) }
    var step by remember { mutableStateOf(-1) }
    var job by remember { mutableStateOf<ForegroundJob?>(null) }
    var jobState by remember { mutableStateOf("Başlamadı") }
    NotificationActionHandler { event ->
        told = if (event.isDefault()) "Bildirim ${event.notificationId} tıklandı"
               else "Bildirim ${event.notificationId}: ${event.actionId}"
    }
    Section("LocalNotificationManager · bildirimler ve uzun işler") {
        Text("Sistemin bildirimleri: düğmeleri, yerinde güncellenen ilerlemesi; uzun bir iş, Android'de ön plan " +
                 "hizmetinde, bildiriminden iptal edilebilir.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Text(if (!notifications.isAvailable()) "Bu platformda bildirim yok"
             else if (allowed) "Bildirimlere izin var" else "Bildirim izni yok (ya da sorulmadı)",
             color = cs.primary, style = typography.bodyMedium)
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { scope.launch { allowed = notifications.requestPermission() } }) { Text("İzin iste") }
            FilledTonalButton(onClick = {
                notifications.notify(1, Notification("Rapor hazır", "yillik-rapor.pdf indirildi",
                    actions = listOf(NotificationAction("open", "Aç"), NotificationAction("folder", "Klasörü göster"))))
            }) { Text("İki düğmeli bildirim") }
            FilledTonalButton(enabled = step < 0, onClick = {
                scope.launch {
                    var i = 0
                    while (i <= 10) {
                        step = i
                        notifications.notify(2, Notification("Eşitleniyor", "Fotoğraflar", progress = NotificationProgress(i * 10)))
                        delay(400)
                        i++
                    }
                    // (its 100% seen a moment before it goes: the web shows an update at most once a second)
                    delay(1600)
                    notifications.cancel(2)
                    step = -1
                }
            }) { Text("İlerleyen bildirim") }
        }
        LinearProgressIndicator(progress = { if (step < 0) 0f else step / 10f }, modifier = Modifier.fillMaxWidth())
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(enabled = job?.isActive() != true, onClick = {
                // (a coroutine of the UI thread's, its waits suspensions: its progress seen over time everywhere, the
                // web too, where a job's thread would be the page's)
                val started = notifications.launchForegroundJob(3, Notification("Dosyalar kopyalanıyor", "Hazırlanıyor"), cancelTitle = "İptal") {
                    var i = 0
                    while (i < 120) {
                        setProgress(i, 120)
                        setMessage("Dosya ${i + 1} / 120")
                        delay(100)
                        i++
                    }
                    setProgress(120, 120)
                }
                job = started
                jobState = "Çalışıyor"
                scope.launch {
                    val end = started.join()
                    jobState = if (end == ForegroundJobState.Completed) "Bitti"
                               else if (end == ForegroundJobState.Cancelled) "İptal edildi" else "Başarısız"
                }
            }) { Text("Uzun iş") }
            OutlinedButton(enabled = job?.isActive() == true, onClick = { job?.cancel() }) { Text("İptal") }
            Text("İş: $jobState", modifier = Modifier.weight(1f))
        }
        Text("Son yanıt: $told", style = typography.bodyMedium)
    }
}
