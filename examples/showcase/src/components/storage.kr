// (stage 19) The app's run-time permissions, all files access and the storage volumes: Accompanist's
// rememberMultiplePermissionsState over a few of Android's permissions (each one's status, asked alone or together,
// the app's settings page after a no for good), all files access through its settings page, and StorageManager's
// volumes with their sizes, told again as a card or a USB drive comes and goes.

// A permission's status, as the section says it.
fun permissionText(status: PermissionStatus): String = when (status) {
    PermissionStatus.Granted -> "verildi"
    PermissionStatus.NotDetermined -> "sorulmadı"
    PermissionStatus.Denied -> "reddedildi (gerekçe gösterilebilir)"
    PermissionStatus.DeniedPermanently -> "kalıcı olarak reddedildi"
    PermissionStatus.Unavailable -> "yok"
}

// A size in bytes as people read it (decimal units, as the system's settings show them).
fun sizeText(bytes: Long): String {
    if (bytes >= 1000000000L) return "${bytes / 1000000000L},${(bytes / 100000000L) % 10L} GB"
    if (bytes >= 1000000L) return "${bytes / 1000000L} MB"
    return "${bytes / 1000L} kB"
}

@Kompozable
fun PermissionsSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val permissions = LocalPermissions.current
    val scope = rememberCoroutineScope()
    var told by remember { mutableStateOf("Henüz sorulmadı") }
    val names = listOf("Kamera", "Mikrofon", "Bildirimler", "Konum")
    val state = rememberMultiplePermissionsState(listOf(Manifest.permission.CAMERA, Manifest.permission.RECORD_AUDIO,
                                                        Manifest.permission.POST_NOTIFICATIONS, Manifest.permission.ACCESS_FINE_LOCATION)) { result ->
        told = if (result.isEmpty()) "Sorulacak izin yoktu" else "${result.values.count { it }} / ${result.size} izin verildi"
    }
    var allFiles by remember { mutableStateOf(permissions.isExternalStorageManager()) }
    Section("İzinler · çalışma zamanı izinleri ve tüm dosyalara erişim") {
        Text("Uygulamanın izinleri: her birinin durumu, tek tek ya da birlikte istenmesi, kalıcı bir \"hayır\"dan sonra " +
                 "uygulamanın ayarları. Masaüstünde yalnızca platformun gerçekten sorduğu izinler (kamera, bildirimler) sorulur.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        state.permissions.forEachIndexed { i, permission ->
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(names[i], modifier = Modifier.width(96.dp), style = typography.titleSmall)
                Text(permissionText(permission.status), modifier = Modifier.weight(1f), style = typography.bodyMedium,
                     color = if (permission.status.isGranted) cs.primary else cs.onSurfaceVariant)
                OutlinedButton(enabled = permission.status.canRequest, onClick = { permission.launchPermissionRequest() }) { Text("İste") }
            }
        }
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(enabled = !state.allPermissionsGranted, onClick = { state.launchMultiplePermissionRequest() }) { Text("Hepsini iste") }
            OutlinedButton(onClick = { permissions.openAppSettings() }) { Text("Uygulama ayarları") }
        }
        Text("Son yanıt: $told", style = typography.bodyMedium)
        HorizontalDivider()
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(if (allFiles) "Tüm dosyalara erişim var" else "Tüm dosyalara erişim yok", modifier = Modifier.weight(1f),
                 color = if (allFiles) cs.primary else cs.onSurfaceVariant, style = typography.bodyMedium)
            FilledTonalButton(enabled = !allFiles, onClick = { scope.launch { allFiles = permissions.requestAllFilesAccess() } }) {
                Text("Erişim iste")
            }
        }
    }
}

@Kompozable
fun StorageVolumesSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val storage = LocalStorageManager.current
    val volumes by rememberStorageVolumes()
    var last by remember { mutableStateOf("Değişiklik yok") }
    StorageVolumeChangeHandler { change ->
        last = when (change) {
            is StorageVolumeChange.Mounted -> "Takıldı: ${change.volume.description}"
            is StorageVolumeChange.Unmounted -> "Çıkarıldı: ${change.volume.description}"
            is StorageVolumeChange.Changed -> "Değişti: ${change.volume.description}"
        }
    }
    Section("StorageManager · depolama birimleri") {
        Text("Sistemin depolama birimleri: adları, yerleri, boyutları; bir SD kart ya da USB bellek takılıp çıkarıldıkça " +
                 "liste yenilenir.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        if (!storage.isAvailable()) {
            Text("Bu platformda depolama birimi listesi yok", color = cs.primary, style = typography.bodyMedium)
        }
        for (volume in volumes) {
            Column(modifier = Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(volume.description, style = typography.titleSmall, modifier = Modifier.weight(1f))
                    if (volume.isPrimary) Text("birincil", color = cs.primary, style = typography.labelMedium)
                    if (volume.isRemovable) Text("çıkarılabilir", color = cs.tertiary, style = typography.labelMedium)
                }
                // (The file system is empty where the platform doesn't say: Android has no public API for it.)
                Text(listOf(volume.directory ?: "erişilemez", volume.fileSystem, "${volume.state}")
                         .filter { it.isNotEmpty() }.joinToString(" · "),
                     color = cs.onSurfaceVariant, style = typography.bodySmall)
                if (volume.totalBytes > 0L) {
                    LinearProgressIndicator(progress = { volume.usedBytes().toFloat() / volume.totalBytes.toFloat() }, modifier = Modifier.fillMaxWidth())
                    Text("${sizeText(volume.freeBytes)} boş / ${sizeText(volume.totalBytes)}", style = typography.bodySmall)
                }
            }
        }
        Text("Son değişiklik: $last", style = typography.bodyMedium)
    }
}
