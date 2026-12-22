::kompoz::__kompoz_feature_qr!("rememberQrCodePainter");
::kompoz::__kompoz_feature_qr!("QrBrush");
::kompoz::__kompoz_feature_qr!("QrLogoPadding");
::kompoz::__kompoz_feature_qr!("QrOptions");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn C(code: impl ::core::convert::Into<::std::string::String>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let p = remember_qr_code_painter(code.clone(), move |this| {
        this.shapes(|this1| {
            this1.set_dark_pixel(QrPixelShape.circle());
            this1.set_ball(QrBallShape.round_corners(0.25_f32));
        });
        this.colors(|this1| {
            this1.set_dark(QrBrush.solid(Color(0xFF1B5E20_i64)));
        });
        this.logo(|this1| {
            this1.set_size(0.2_f32);
            this1.set_padding(QrLogoPadding.Natural(0.1_f32));
        });
        this.set_error_correction_level(QrErrorCorrectionLevel::High);
    });
    let o = qr_options(|this: &mut QrOptionsBuilderScope| {
        this.shapes(
            central_symmetry = false,
            block = |this1| {
                this1.set_dark_pixel(QrPixelShape.circle(size = 0.9_f32));
            },
        );
    });
}
