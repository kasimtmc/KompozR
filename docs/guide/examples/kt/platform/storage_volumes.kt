package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.storage.volumes.*
import plyg.kompozr.ui.*

// The drives a backup can go to: the removable ones, each with its free space, the list kept up to date as drives
// come and go; a line says what changed last.
@Kompozable
fun BackupTargets() {
    val volumes by rememberStorageVolumes()
    var last by remember { mutableStateOf("") }
    StorageVolumeChangeHandler { change ->
        last = when (change) {
            is StorageVolumeChange.Mounted -> "${change.volume.description} plugged in"
            is StorageVolumeChange.Unmounted -> "${change.volume.description} taken out"
            is StorageVolumeChange.Changed -> "${change.volume.description} changed"
        }
    }
    Column {
        val drives = volumes.filter { it.isRemovable && it.isMounted() }
        if (drives.isEmpty()) Text("Plug in a drive")
        for (drive in drives) {
            Text("${drive.description}: ${drive.freeBytes / 1000000} MB free")
        }
        Text(last)
    }
}
