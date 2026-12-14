use kompoz::prelude::*;
use std::rc::Rc;

// A pairing screen: this device's link as a QR code (qrose's rounded pixels and round eyes, in green), and a button
// that scans the other device's code instead; the scanner asks for the camera itself.
#[kompozable]
pub fn Pairing(link: String) {
    let mut scanning = remember(mutable_state_of(false));
    let mut paired = remember(mutable_state_of(String::new()));
    let code = remember_qr_code_painter(link, |o: &mut QrOptionsBuilderScope| {
        o.shapes(|s| {
            s.set_dark_pixel(QrPixelShape.round_corners());
            s.set_ball(QrBallShape.circle());
        });
        o.colors(|c| c.set_dark(QrBrush.solid(Color::from_argb(0xFF1B_5E20))));
    });
    Column(
        content = {
            if scanning {
                QrScanner(
                    on_result = |result: QrScanResult| {
                        paired = result.text;
                        scanning = false;
                    },
                    on_cancel = { scanning = false },
                    modifier = Modifier.size(300.dp()),
                );
            } else {
                Image(Rc::new(code.clone()), Some("Pairing code".into()), modifier = Modifier.size(200.dp()));
                Button(on_click = { scanning = true }, content = { Text("Scan") });
            }
            if !paired.is_empty() {
                Text(format!("Paired with {paired}"));
            }
        },
    );
}
