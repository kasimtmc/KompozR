package guide.graphics

import plyg.kompozr.graphics.*
import plyg.kompozr.ui.Canvas
import plyg.kompozr.ui.Paint

// A part of a photo written as a JPEG: an Ultra HDR one stays one, its gain map (a smaller picture of its own,
// stretched over the photo) cropped the same, and a photo in colors of its own (a phone's, Display P3) is written in
// them, with its profile.
fun cropped(photoFile: ByteArray, left: Float, top: Float, width: Float, height: Float): ByteArray? {
    val size = ImageRequestSize.original().withAllowHdr(true)
    val photo = decodeImageOriented(photoFile, size, ExifOrientationPolicy.RespectAll) ?: return null
    fun part(of: ImageBitmap): ImageBitmap {
        val x = of.width.toFloat() / photo.width.toFloat()
        val y = of.height.toFloat() / photo.height.toFloat()
        val part = ImageBitmap((width * x).toInt(), (height * y).toInt())
        Canvas(part).drawImage(of, Offset(-left * x, -top * y), Paint())
        return part
    }
    val gainmap = photo.gainmap()?.let { it.withGainmapContents(part(it.gainmapContents)) }
    val exif = readExif(photoFile)?.let { exifWithOrientation(it, ExifOrientation.NORMAL) }
    val options = JpegOptions(92).withExif(exif).withIccProfile(readIccProfile(photoFile))
    return part(photo).encodeJpeg(options.withGainmap(gainmap))
}
