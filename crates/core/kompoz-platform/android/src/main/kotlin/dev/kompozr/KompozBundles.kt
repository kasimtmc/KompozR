package dev.kompozr

import android.os.Bundle
import android.os.Parcelable

/**
 * An android.os.Bundle as KompozBundleWire's values (a `Map<String, Any?>`) and back: what crosses JNI of a bundle
 * (an intent's extras, a broadcast's result, a content provider's call and answer). A Parcelable other than a Bundle
 * crosses as its text (a Uri's string).
 */
object KompozBundles {
    /** A bundle's values as KompozBundleWire writes them. */
    @JvmStatic
    fun toMap(bundle: Bundle?): Map<String, Any?>? {
        bundle ?: return null
        val out = LinkedHashMap<String, Any?>()
        for (key in bundle.keySet()) {
            @Suppress("DEPRECATION")
            out[key] = plain(bundle.get(key))
        }
        return out
    }

    private fun plain(v: Any?): Any? = when (v) {
        is Bundle -> toMap(v)
        is List<*> -> v.map { plain(it) }
        is Array<*> -> if (v.all { it == null || it is CharSequence }) v else v.map { plain(it) }
        is Parcelable -> v.toString()
        else -> v
    }

    /** A bundle of KompozBundleWire's values. */
    @JvmStatic
    fun toBundle(map: Map<String, Any?>?): Bundle? {
        map ?: return null
        val b = Bundle()
        for ((k, v) in map) {
            when (v) {
                null -> b.putString(k, null)
                is Boolean -> b.putBoolean(k, v)
                is Int -> b.putInt(k, v)
                is Long -> b.putLong(k, v)
                is Float -> b.putFloat(k, v)
                is Double -> b.putDouble(k, v)
                is String -> b.putString(k, v)
                is IntArray -> b.putIntArray(k, v)
                is LongArray -> b.putLongArray(k, v)
                is FloatArray -> b.putFloatArray(k, v)
                is DoubleArray -> b.putDoubleArray(k, v)
                is BooleanArray -> b.putBooleanArray(k, v)
                is Map<*, *> -> {
                    @Suppress("UNCHECKED_CAST")
                    b.putBundle(k, toBundle(v as Map<String, Any?>))
                }
                is Array<*> -> b.putStringArray(k, v.map { it as String? }.toTypedArray())
                is List<*> -> when {
                    v.all { it == null || it is String } -> {
                        @Suppress("UNCHECKED_CAST")
                        b.putStringArrayList(k, ArrayList(v as List<String?>))
                    }
                    v.all { it is Int } -> {
                        @Suppress("UNCHECKED_CAST")
                        b.putIntegerArrayList(k, ArrayList(v as List<Int>))
                    }
                    else -> {
                        @Suppress("UNCHECKED_CAST")
                        b.putParcelableArrayList(k, ArrayList((v as List<Map<String, Any?>?>).map { toBundle(it) }))
                    }
                }
            }
        }
        return b
    }
}
