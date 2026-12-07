package guide.graphics

import plyg.kompozr.graphics.*
import plyg.kompozr.ui.Canvas
import plyg.kompozr.ui.Paint

// A photo at its full size with a frame round it, written as a JPEG with the photo's EXIF metadata (marked
// upright: its pixels were turned as it said). A bitmap bigger than the GPU's textures is drawn in tiles.
fun framed(photoFile: ByteArray, border: Int): ByteArray? {
    val photo = decodeImageOriented(photoFile, ImageRequestSize.original(), ExifOrientationPolicy.RespectAll)
        ?: return null
    val width = photo.width + 2 * border
    val height = photo.height + 2 * border
    val framed = ImageBitmap(width, height)
    // (What a canvas draws reaches the bitmap as the canvas goes: here, at the end of the statement.)
    Canvas(framed).apply {
        drawRect(Rect(0f, 0f, width.toFloat(), height.toFloat()), Paint().apply { color = Color.White })
        drawImage(photo, Offset(border.toFloat(), border.toFloat()), Paint())
    }
    val exif = readExif(photoFile)?.let { exifWithOrientation(it, ExifOrientation.NORMAL) }
    return framed.encodeJpeg(JpegOptions(92).withExif(exif))
}
