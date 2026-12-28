package dev.kompozr

import android.annotation.TargetApi
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.os.Build
import android.view.ActionMode
import android.view.ContextThemeWrapper
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.View
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import kotlin.math.ceil
import kotlin.math.floor

/**
 * (stage 20) The platform's own context menu of a KompozR app (kompoz-ui's PlatformContextMenu): Android's floating
 * toolbar (a floating ActionMode) over a rect of the view, with the app's items — in the row while there is room,
 * or behind its overflow button as each says; icons as the toolbar shows them (beside the texts of its overflow
 * panel: an item with an icon is put in the text assist group, the one whose icons it shows; the app draws them in
 * the toolbar's text color, [contentColor]); submenus' items listed in their
 * place (the toolbar has no submenus); disabled items and checks left out by the toolbar (checkable items marked for
 * it all the same); the text actions labelled with the system's own strings — and
 * the item picked told back to the app as the menu closes ([KompozView.contextMenuClosed]), however it closes. Light
 * or dark as the app is (`dark`: its night mode applied; the activity's theme made so, [KompozActivity.toolbarTheme],
 * whose `isLightTheme` the toolbar takes its theme from), not as the system is. As a
 * menu it closes as the screen is touched elsewhere (that gesture left out: a press outside a menu closes it, as a
 * PopupMenu's) or as back is pressed; as a text selection's toolbar (`floating`) it stays while the selection is
 * touched, moving as it is shown again.
 *
 * Its methods `show` and `dismiss` are the app's (through KompozView's `showContextMenu` and `dismissContextMenu`).
 */
internal class KompozContextMenu(private val view: KompozView) {
    private var mode: ActionMode? = null
    private var id = 0L
    private var floating = false
    private var titles: Array<String> = emptyArray()
    private var info = IntArray(0)
    private var pixels = IntArray(0)
    private val rect = Rect()
    /** The entry picked, as the menu closes (-1: none). */
    private var picked = -1
    /** Its entries changed since its items were made. */
    private var changed = false
    /** A touch elsewhere closed the menu: the rest of its gesture is left out. */
    private var swallowing = false
    /** (Android 13+) Back taken while a menu shows. */
    private var backCallback: Any? = null

    private val callback = object : ActionMode.Callback2() {
        override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
            fill(menu)
            return true
        }

        /** Its items made again where they changed (shown again with others). */
        override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
            if (!changed) return false
            changed = false
            menu.clear()
            fill(menu)
            return true
        }

        override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
            val index = item.itemId - 1
            if (index < 0 || index >= titles.size || item.hasSubMenu()) return false
            picked = index
            mode.finish()
            return true
        }

        override fun onDestroyActionMode(mode: ActionMode) {
            if (this@KompozContextMenu.mode !== mode) return
            this@KompozContextMenu.mode = null
            stopTakingBack()
            val pick = picked
            picked = -1
            view.contextMenuClosed(id, pick)
        }

        override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) = outRect.set(rect)
    }

    /**
     * Menu `id` shown over `values` (`[left, top, right, bottom]`, px in the view), light or dark as `dark` says:
     * its entries' `titles`, their numbers in `info` (kompoz-platform's app::context_menu: [INFO] each) and their
     * icons' ARGB `pixels`, one after another. The same number again (a toolbar shown again): moved, its items made
     * again if they changed.
     */
    fun show(
        id: Long,
        values: FloatArray,
        floating: Boolean,
        dark: Boolean,
        titles: Array<String>,
        info: IntArray,
        pixels: IntArray,
    ) {
        if (values.size < 4) return
        (view.context as? KompozActivity)?.toolbarTheme(dark)
        rect.set(floor(values[0]).toInt(), floor(values[1]).toInt(), ceil(values[2]).toInt(), ceil(values[3]).toInt())
        val current = mode
        if (current != null && this.id == id) {
            val same = this.titles.contentEquals(titles) && this.info.contentEquals(info) && this.pixels.contentEquals(pixels)
            this.titles = titles
            this.info = info
            this.pixels = pixels
            if (!same) {
                changed = true
                current.invalidate()
            }
            current.invalidateContentRect()
            return
        }
        if (current != null) {
            // (another menu shown over it: the one before closed, told as dismissed)
            this.mode = null
            stopTakingBack()
            current.finish()
            view.contextMenuClosed(this.id, -1)
        }
        this.id = id
        this.floating = floating
        this.titles = titles
        this.info = info
        this.pixels = pixels
        picked = -1
        changed = false
        mode = view.startActionMode(callback, ActionMode.TYPE_FLOATING)
        if (mode == null) {
            view.contextMenuClosed(id, -1)
        } else if (!floating) {
            takeBack()
        }
    }

    /** Menu `id` closed by the app: nothing told back. */
    fun dismiss(id: Long) {
        val current = mode
        if (current == null || this.id != id) return
        mode = null
        stopTakingBack()
        current.finish()
    }

    /** Closed with the view (nothing told back: the app's view is gone). */
    fun hide() {
        val current = mode ?: return
        mode = null
        stopTakingBack()
        current.finish()
    }

    /**
     * Whether a touch is the menu's: a press while a menu (not a toolbar) shows closes it, and that gesture is left
     * out until it ends.
     */
    fun touched(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN && mode != null && !floating) {
            swallowing = true
            mode?.finish()
        }
        if (!swallowing) return false
        if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) {
            swallowing = false
        }
        return true
    }

    /** Whether the back key is the menu's (a menu shows): it closes it as the key goes up. */
    fun key(event: KeyEvent): Boolean {
        if (event.keyCode != KeyEvent.KEYCODE_BACK || mode == null || floating) return false
        if (event.action == KeyEvent.ACTION_UP && !event.isCanceled) mode?.finish()
        return true
    }

    /**
     * The menu's items, made of the entries: a separator starts a new group (the floating toolbar draws no line
     * between groups); an item with an icon is put in the text assist group, the one group whose icons the toolbar
     * shows (beside the text, in its overflow panel: its row shows texts only).
     */
    private fun fill(menu: Menu) {
        val menus = arrayOfNulls<Menu>(titles.size)
        var group = 0
        var offset = 0
        for (i in titles.indices) {
            val o = i * INFO
            if (o + INFO > info.size) break
            val parent = info[o]
            val kind = info[o + 1]
            val flags = info[o + 2]
            val role = info[o + 3]
            val icon = icon(info[o + 4], info[o + 5], offset)
            offset += info[o + 4] * info[o + 5]
            val target = if (parent < 0) menu else menus.getOrNull(parent) ?: continue
            val itemGroup = if (icon != null) android.R.id.textAssist else group
            when (kind) {
                KIND_SEPARATOR -> group++
                KIND_SUBMENU -> {
                    val sub = target.addSubMenu(itemGroup, i + 1, i, titles[i])
                    sub.item.isEnabled = flags and ENABLED != 0
                    icon?.let { sub.item.icon = it }
                    menus[i] = sub
                }
                else -> {
                    val item = target.add(itemGroup, i + 1, i, roleTitle(role) ?: titles[i])
                    item.isEnabled = flags and ENABLED != 0
                    if (flags and CHECKABLE != 0) {
                        item.isCheckable = true
                        item.isChecked = flags and CHECKED != 0
                    }
                    item.setShowAsAction(
                        if (flags and OVERFLOW != 0) MenuItem.SHOW_AS_ACTION_NEVER else MenuItem.SHOW_AS_ACTION_IF_ROOM,
                    )
                    icon?.let { item.icon = it }
                }
            }
        }
    }

    /**
     * The color the floating toolbar draws its texts in (what the app draws an item's icon in), dark or light as
     * `dark` says (the app's): the primary text color of the toolbar's theme — the device default's dark or light
     * one, as the toolbar chooses it by the activity's theme ([KompozActivity.toolbarTheme] makes it the app's).
     */
    fun contentColor(dark: Boolean): Int {
        val theme = if (dark) android.R.style.Theme_DeviceDefault else android.R.style.Theme_DeviceDefault_Light
        val themed = ContextThemeWrapper(view.context, theme)
        val a = themed.obtainStyledAttributes(intArrayOf(android.R.attr.textColorPrimary))
        try {
            return a.getColor(0, if (dark) Color.WHITE else Color.BLACK)
        } finally {
            a.recycle()
        }
    }

    /** The icon of `width` by `height` pixels at `offset` in [pixels] (none: none). */
    private fun icon(width: Int, height: Int, offset: Int): Drawable? {
        if (width <= 0 || height <= 0 || offset + width * height > pixels.size) return null
        val bitmap = Bitmap.createBitmap(pixels, offset, width, width, height, Bitmap.Config.ARGB_8888)
        return BitmapDrawable(view.resources, bitmap)
    }

    /** The system's text for a text action (`ROLE_*`), in its language. */
    private fun roleTitle(role: Int): String? = when (role) {
        ROLE_CUT -> view.context.getString(android.R.string.cut)
        ROLE_COPY -> view.context.getString(android.R.string.copy)
        ROLE_PASTE -> view.context.getString(android.R.string.paste)
        ROLE_SELECT_ALL -> view.context.getString(android.R.string.selectAll)
        ROLE_AUTOFILL -> view.context.getString(android.R.string.autofill)
        else -> null
    }

    /** (Android 13+) Back closes the menu while it shows, before what the app takes back for. */
    private fun takeBack() {
        if (Build.VERSION.SDK_INT >= 33) backCallback = Api33.register(this)
    }

    private fun stopTakingBack() {
        if (Build.VERSION.SDK_INT >= 33) Api33.unregister(view, backCallback)
        backCallback = null
    }

    @TargetApi(33)
    private object Api33 {
        fun register(menu: KompozContextMenu): Any? {
            val dispatcher = menu.view.findOnBackInvokedDispatcher() ?: return null
            val callback = OnBackInvokedCallback { menu.mode?.finish() }
            dispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_OVERLAY, callback)
            return callback
        }

        fun unregister(view: View, callback: Any?) {
            val back = callback as? OnBackInvokedCallback ?: return
            view.findOnBackInvokedDispatcher()?.unregisterOnBackInvokedCallback(back)
        }
    }

    companion object {
        // An entry's numbers (kompoz-platform's app::context_menu): parent, kind, flags, role, icon width, height.
        private const val INFO = 6
        private const val KIND_SEPARATOR = 1
        private const val KIND_SUBMENU = 2
        private const val ENABLED = 1
        private const val CHECKABLE = 2
        private const val CHECKED = 4
        private const val OVERFLOW = 8
        private const val ROLE_CUT = 1
        private const val ROLE_COPY = 2
        private const val ROLE_PASTE = 3
        private const val ROLE_SELECT_ALL = 4
        private const val ROLE_AUTOFILL = 5
    }
}
