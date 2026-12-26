//! A small PDF document made for the tests: page 0 is 200 x 100 points, its left half filled black; page 1 is
//! 100 x 200 points, its top half filled red (PDF's y grows upwards).

#![allow(dead_code)]

/// The document's bytes, its cross-reference table's offsets right.
pub fn sample_pdf() -> Vec<u8> {
    let page0 = "0 0 0 rg 0 0 100 100 re f";
    let page1 = "1 0 0 rg 0 100 100 100 re f";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 5 0 R /Resources << >> >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Contents 6 0 R /Resources << >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{page0}\nendstream", page0.len() + 1),
        format!("<< /Length {} >>\nstream\n{page1}\nendstream", page1.len() + 1),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes(),
    );
    out
}

/// The document written to a file of the temporary folder named after `name`; its path.
pub fn sample_pdf_file(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("kompoz-pdf-{name}-{}.pdf", std::process::id()));
    std::fs::write(&path, sample_pdf()).unwrap();
    path.to_string_lossy().into_owned()
}

/// The RGBA of pixel (`x`, `y`) of a bitmap's straight RGBA rows `width` wide.
pub fn pixel(rgba: &[u8], width: i32, x: i32, y: i32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}
