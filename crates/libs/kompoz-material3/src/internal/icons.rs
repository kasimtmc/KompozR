//! The icons material3's components draw themselves, as Compose's internal Icons.kt: copies of a few of
//! material-icons-core's (a menu's arrows, a chip's check, a date picker's calendar, a time picker's clock and
//! keyboard, …), so that material3 needn't depend on the icons. Each is an [`ImageVector`] built the first time it is
//! asked for and shared after (Compose's backing `_name` fields), as the icons crate builds its own.
//!
//! In Kotlin's syntax, `Icons.Filled.Close` is `Icons::Filled::Close()`.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/internal/Icons.kt` (Copyright 2024 The Android Open
//! Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use kompoz_graphics::{
    Color, DefaultFillType, DefaultTintBlendMode, Dp, ImageVector, ImageVectorBuilder, PathBuilder, PathFillType,
    SolidColor, StrokeCap, StrokeJoin, VectorPath,
};

/// Material's icons material3 draws (Compose's internal `object Icons`): a module a theme, a function an icon.
pub(crate) mod Icons {
    /// The icons mirrored right to left (Compose's internal `Icons.AutoMirrored`).
    pub(crate) mod AutoMirrored {
        /// Compose's internal `Icons.AutoMirrored.Filled`.
        pub(crate) mod Filled {
            use super::super::super::{material_icon, material_path};
            use kompoz_graphics::ImageVector;
            use std::sync::OnceLock;

            /// An arrow to the left, to the start right to left (Compose's internal
            /// `Icons.AutoMirrored.Filled.KeyboardArrowLeft`).
            pub(crate) fn KeyboardArrowLeft() -> ImageVector {
                static ICON: OnceLock<ImageVector> = OnceLock::new();
                ICON.get_or_init(|| {
                    material_icon("AutoMirrored.Filled.KeyboardArrowLeft", true, |b| {
                        material_path(b, |p| {
                            p.move_to(15.41, 16.59);
                            p.line_to(10.83, 12.0);
                            p.line_to_relative(4.58, -4.59);
                            p.line_to(14.0, 6.0);
                            p.line_to_relative(-6.0, 6.0);
                            p.line_to_relative(6.0, 6.0);
                            p.line_to_relative(1.41, -1.41);
                            p.close();
                        });
                    })
                })
                .clone()
            }

            /// An arrow to the right, to the end right to left (Compose's internal
            /// `Icons.AutoMirrored.Filled.KeyboardArrowRight`).
            pub(crate) fn KeyboardArrowRight() -> ImageVector {
                static ICON: OnceLock<ImageVector> = OnceLock::new();
                ICON.get_or_init(|| {
                    material_icon("AutoMirrored.Filled.KeyboardArrowRight", true, |b| {
                        material_path(b, |p| {
                            p.move_to(8.59, 16.59);
                            p.line_to(13.17, 12.0);
                            p.line_to(8.59, 7.41);
                            p.line_to(10.0, 6.0);
                            p.line_to_relative(6.0, 6.0);
                            p.line_to_relative(-6.0, 6.0);
                            p.line_to_relative(-1.41, -1.41);
                            p.close();
                        });
                    })
                })
                .clone()
            }
        }
    }

    /// Compose's internal `Icons.Filled`.
    pub(crate) mod Filled {
        use super::super::{material_icon, material_path};
        use kompoz_graphics::ImageVector;
        use std::sync::OnceLock;

        /// A cross (Compose's internal `Icons.Filled.Close`).
        pub(crate) fn Close() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.Close", false, |b| {
                    material_path(b, |p| {
                        p.move_to(19.0, 6.41);
                        p.line_to(17.59, 5.0);
                        p.line_to(12.0, 10.59);
                        p.line_to(6.41, 5.0);
                        p.line_to(5.0, 6.41);
                        p.line_to(10.59, 12.0);
                        p.line_to(5.0, 17.59);
                        p.line_to(6.41, 19.0);
                        p.line_to(12.0, 13.41);
                        p.line_to(17.59, 19.0);
                        p.line_to(19.0, 17.59);
                        p.line_to(13.41, 12.0);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A plus (material-icons-core's `Icons.Filled.Add`): a number field's increase button (stage 16 C1).
        pub(crate) fn Add() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.Add", false, |b| {
                    material_path(b, |p| {
                        p.move_to(19.0, 13.0);
                        p.horizontal_line_to_relative(-6.0);
                        p.vertical_line_to_relative(6.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.vertical_line_to_relative(-6.0);
                        p.horizontal_line_to(5.0);
                        p.vertical_line_to_relative(-2.0);
                        p.horizontal_line_to_relative(6.0);
                        p.vertical_line_to(5.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(6.0);
                        p.horizontal_line_to_relative(6.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A minus (material-icons-extended's `Icons.Filled.Remove`): a number field's decrease button.
        pub(crate) fn Remove() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.Remove", false, |b| {
                    material_path(b, |p| {
                        p.move_to(19.0, 13.0);
                        p.horizontal_line_to(5.0);
                        p.vertical_line_to_relative(-2.0);
                        p.horizontal_line_to_relative(14.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A check mark (Compose's internal `Icons.Filled.Check`).
        pub(crate) fn Check() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.Check", false, |b| {
                    material_path(b, |p| {
                        p.move_to(9.0, 16.17);
                        p.line_to(4.83, 12.0);
                        p.line_to_relative(-1.42, 1.41);
                        p.line_to(9.0, 19.0);
                        p.line_to(21.0, 7.0);
                        p.line_to_relative(-1.41, -1.41);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A pencil (Compose's internal `Icons.Filled.Edit`).
        pub(crate) fn Edit() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.Edit", false, |b| {
                    material_path(b, |p| {
                        p.move_to(3.0, 17.25);
                        p.vertical_line_to(21.0);
                        p.horizontal_line_to_relative(3.75);
                        p.line_to(17.81, 9.94);
                        p.line_to_relative(-3.75, -3.75);
                        p.line_to(3.0, 17.25);
                        p.close();
                        p.move_to(20.71, 7.04);
                        p.curve_to_relative(0.39, -0.39, 0.39, -1.02, 0.0, -1.41);
                        p.line_to_relative(-2.34, -2.34);
                        p.curve_to_relative(-0.39, -0.39, -1.02, -0.39, -1.41, 0.0);
                        p.line_to_relative(-1.83, 1.83);
                        p.line_to_relative(3.75, 3.75);
                        p.line_to_relative(1.83, -1.83);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A calendar (Compose's internal `Icons.Filled.DateRange`).
        pub(crate) fn DateRange() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.DateRange", false, |b| {
                    material_path(b, |p| {
                        p.move_to(9.0, 11.0);
                        p.line_to(7.0, 11.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(-2.0);
                        p.close();
                        p.move_to(13.0, 11.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(-2.0);
                        p.close();
                        p.move_to(17.0, 11.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(-2.0);
                        p.close();
                        p.move_to(19.0, 4.0);
                        p.horizontal_line_to_relative(-1.0);
                        p.line_to(18.0, 2.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.vertical_line_to_relative(2.0);
                        p.line_to(8.0, 4.0);
                        p.line_to(8.0, 2.0);
                        p.line_to(6.0, 2.0);
                        p.vertical_line_to_relative(2.0);
                        p.line_to(5.0, 4.0);
                        p.curve_to_relative(-1.11, 0.0, -1.99, 0.9, -1.99, 2.0);
                        p.line_to(3.0, 20.0);
                        p.curve_to_relative(0.0, 1.1, 0.89, 2.0, 2.0, 2.0);
                        p.horizontal_line_to_relative(14.0);
                        p.curve_to_relative(1.1, 0.0, 2.0, -0.9, 2.0, -2.0);
                        p.line_to(21.0, 6.0);
                        p.curve_to_relative(0.0, -1.1, -0.9, -2.0, -2.0, -2.0);
                        p.close();
                        p.move_to(19.0, 20.0);
                        p.line_to(5.0, 20.0);
                        p.line_to(5.0, 9.0);
                        p.horizontal_line_to_relative(14.0);
                        p.vertical_line_to_relative(11.0);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A triangle pointing down (Compose's internal `Icons.Filled.ArrowDropDown`).
        pub(crate) fn ArrowDropDown() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.ArrowDropDown", false, |b| {
                    material_path(b, |p| {
                        p.move_to(7.0, 10.0);
                        p.line_to_relative(5.0, 5.0);
                        p.line_to_relative(5.0, -5.0);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// Three dots one above the other (Compose's internal `Icons.Filled.MoreVert`).
        pub(crate) fn MoreVert() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.MoreVert", false, |b| {
                    material_path(b, |p| {
                        p.move_to(12.0, 8.0);
                        p.curve_to_relative(1.1, 0.0, 2.0, -0.9, 2.0, -2.0);
                        p.reflective_curve_to_relative(-0.9, -2.0, -2.0, -2.0);
                        p.reflective_curve_to_relative(-2.0, 0.9, -2.0, 2.0);
                        p.reflective_curve_to_relative(0.9, 2.0, 2.0, 2.0);
                        p.close();
                        p.move_to(12.0, 10.0);
                        p.curve_to_relative(-1.1, 0.0, -2.0, 0.9, -2.0, 2.0);
                        p.reflective_curve_to_relative(0.9, 2.0, 2.0, 2.0);
                        p.reflective_curve_to_relative(2.0, -0.9, 2.0, -2.0);
                        p.reflective_curve_to_relative(-0.9, -2.0, -2.0, -2.0);
                        p.close();
                        p.move_to(12.0, 16.0);
                        p.curve_to_relative(-1.1, 0.0, -2.0, 0.9, -2.0, 2.0);
                        p.reflective_curve_to_relative(0.9, 2.0, 2.0, 2.0);
                        p.reflective_curve_to_relative(2.0, -0.9, 2.0, -2.0);
                        p.reflective_curve_to_relative(-0.9, -2.0, -2.0, -2.0);
                        p.close();
                    });
                })
            })
            .clone()
        }
        /// A clock, filled (Compose's internal `Icons.Filled.Schedule`, new in 1.6: the time picker dialog's toggle).
        // (6.28 there is a coordinate of Compose's path, not 2π)
        #[allow(clippy::approx_constant)]
        pub(crate) fn Schedule() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.Schedule", false, |b| {
                    material_path(b, |p| {
                        p.move_to(15.3, 16.7);
                        p.line_to_relative(1.4, -1.4);
                        p.line_to(13.0, 11.6);
                        p.vertical_line_to(7.0);
                        p.horizontal_line_to(11.0);
                        p.vertical_line_to_relative(5.4);
                        p.line_to_relative(4.3, 4.3);
                        p.close();
                        p.move_to(12.0, 22.0);
                        p.quad_to(9.93, 22.0, 8.1, 21.21);
                        p.quad_to(6.28, 20.43, 4.93, 19.08);
                        p.quad_to(3.58, 17.73, 2.79, 15.9);
                        p.reflective_quad_to(2.0, 12.0);
                        p.quad_to(2.0, 9.92, 2.79, 8.1);
                        p.quad_to(3.58, 6.27, 4.93, 4.93);
                        p.quad_to(6.28, 3.57, 8.1, 2.79);
                        p.quad_to(9.93, 2.0, 12.0, 2.0);
                        p.reflective_quad_to_relative(3.9, 0.79);
                        p.reflective_quad_to_relative(3.17, 2.14);
                        p.quad_to_relative(1.35, 1.35, 2.14, 3.17);
                        p.quad_to(22.0, 9.92, 22.0, 12.0);
                        p.reflective_quad_to_relative(-0.79, 3.9);
                        p.reflective_quad_to_relative(-2.14, 3.17);
                        p.quad_to_relative(-1.35, 1.35, -3.17, 2.14);
                        p.reflective_quad_to(12.0, 22.0);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A keyboard, filled (Compose's internal `Icons.Filled.Keyboard`, new in 1.6: the time picker dialog's toggles).
        pub(crate) fn Keyboard() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.Keyboard", false, |b| {
                    material_path(b, |p| {
                        p.move_to(4.0, 19.0);
                        p.quad_to(3.18, 19.0, 2.59, 18.41);
                        p.reflective_quad_to(2.0, 17.0);
                        p.vertical_line_to(7.0);
                        p.quad_to(2.0, 6.18, 2.59, 5.59);
                        p.reflective_quad_to(4.0, 5.0);
                        p.horizontal_line_to(20.0);
                        p.quad_to_relative(0.83, 0.0, 1.41, 0.59);
                        p.quad_to(22.0, 6.18, 22.0, 7.0);
                        p.vertical_line_to(17.0);
                        p.quad_to_relative(0.0, 0.82, -0.59, 1.41);
                        p.reflective_quad_to(20.0, 19.0);
                        p.horizontal_line_to(4.0);
                        p.close();
                        p.move_to(8.0, 16.0);
                        p.horizontal_line_to_relative(8.0);
                        p.vertical_line_to(14.0);
                        p.horizontal_line_to(8.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to(5.0, 13.0);
                        p.horizontal_line_to(7.0);
                        p.vertical_line_to(11.0);
                        p.horizontal_line_to(5.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(11.0);
                        p.horizontal_line_to(8.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(11.0);
                        p.horizontal_line_to(11.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(11.0);
                        p.horizontal_line_to(14.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(11.0);
                        p.horizontal_line_to(17.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to(5.0, 10.0);
                        p.horizontal_line_to(7.0);
                        p.vertical_line_to(8.0);
                        p.horizontal_line_to(5.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(8.0);
                        p.horizontal_line_to(8.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(8.0);
                        p.horizontal_line_to(11.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(8.0);
                        p.horizontal_line_to(14.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                        p.move_to_relative(3.0, 0.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to(8.0);
                        p.horizontal_line_to(17.0);
                        p.vertical_line_to_relative(2.0);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A hand swiping up and down (Compose's internal `Icons.Filled.SwipeVertical`, new in 1.6: the toggle to the time picker's scroll mode).
        pub(crate) fn SwipeVertical() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Filled.SwipeVertical", false, |b| {
                    material_path(b, |p| {
                        p.move_to(16.45, 20.83);
                        p.quad_to_relative(-0.57, 0.2, -1.16, 0.19);
                        p.reflective_quad_to(14.15, 20.73);
                        p.line_to(7.6, 17.68);
                        p.line_to_relative(0.45, -1.0);
                        p.quad_to_relative(0.25, -0.5, 0.7, -0.81);
                        p.reflective_quad_to_relative(1.0, -0.36);
                        p.line_to_relative(1.7, -0.13);
                        p.line_to(8.65, 7.7);
                        p.quad_to(8.5, 7.3, 8.68, 6.94);
                        p.reflective_quad_to(9.25, 6.43);
                        p.quad_to_relative(0.4, -0.15, 0.76, 0.02);
                        p.reflective_quad_to_relative(0.51, 0.57);
                        p.line_to_relative(2.4, 6.58);
                        p.line_to_relative(0.95, -0.35);
                        p.line_to(12.95, 10.68);
                        p.quad_to(12.8, 10.27, 12.93, 9.79);
                        p.reflective_quad_to(13.45, 9.15);
                        p.reflective_quad_to_relative(0.76, 0.03);
                        p.reflective_quad_to_relative(0.51, 0.58);
                        p.line_to_relative(1.02, 2.82);
                        p.line_to_relative(0.93, -0.35);
                        p.line_to(16.0, 10.35);
                        p.quad_to(15.85, 9.95, 16.03, 9.59);
                        p.quad_to(16.2, 9.23, 16.6, 9.07);
                        p.reflective_quad_to(17.36, 9.1);
                        p.quad_to_relative(0.36, 0.17, 0.51, 0.57);
                        p.line_to_relative(0.68, 1.88);
                        p.line_to(19.5, 11.2);
                        p.quad_to_relative(-0.15, -0.4, 0.03, -0.76);
                        p.quad_to(19.7, 10.07, 20.1, 9.92);
                        p.reflective_quad_to_relative(0.76, 0.03);
                        p.reflective_quad_to_relative(0.51, 0.57);
                        p.line_to_relative(1.38, 3.75);
                        p.quad_to_relative(0.58, 1.58, -0.11, 3.06);
                        p.quad_to_relative(-0.69, 1.49, -2.26, 2.06);
                        p.line_to_relative(-3.93, 1.43);
                        p.close();
                        p.move_to(2.0, 22.0);
                        p.vertical_line_to(20.5);
                        p.horizontal_line_to(4.03);
                        p.quad_to(2.55, 18.7, 1.78, 16.52);
                        p.reflective_quad_to(1.0, 12.0);
                        p.reflective_quad_to(1.78, 7.47);
                        p.reflective_quad_to(4.03, 3.5);
                        p.horizontal_line_to(2.0);
                        p.vertical_line_to(2.0);
                        p.horizontal_line_to(7.0);
                        p.vertical_line_to(7.0);
                        p.horizontal_line_to(5.5);
                        p.vertical_line_to(4.1);
                        p.quad_to(4.05, 5.75, 3.28, 7.77);
                        p.reflective_quad_to(2.5, 12.0);
                        p.reflective_quad_to_relative(0.78, 4.23);
                        p.reflective_quad_to(5.5, 19.9);
                        p.vertical_line_to(17.0);
                        p.horizontal_line_to(7.0);
                        p.vertical_line_to_relative(5.0);
                        p.horizontal_line_to(2.0);
                        p.close();
                    });
                })
            })
            .clone()
        }
    }

    /// Compose's internal `Icons.Outlined`.
    pub(crate) mod Outlined {
        use super::super::{material_icon, material_path};
        use kompoz_graphics::ImageVector;
        use std::sync::OnceLock;

        /// A clock (Compose's internal `Icons.Outlined.Schedule`).
        pub(crate) fn Schedule() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Outlined.Schedule", false, |b| {
                    material_path(b, |p| {
                        p.move_to(11.99, 2.0);
                        p.curve_to(6.47, 2.0, 2.0, 6.48, 2.0, 12.0);
                        p.reflective_curve_to_relative(4.47, 10.0, 9.99, 10.0);
                        p.curve_to(17.52, 22.0, 22.0, 17.52, 22.0, 12.0);
                        p.reflective_curve_to(17.52, 2.0, 11.99, 2.0);
                        p.close();
                        p.move_to(12.0, 20.0);
                        p.curve_to_relative(-4.42, 0.0, -8.0, -3.58, -8.0, -8.0);
                        p.reflective_curve_to_relative(3.58, -8.0, 8.0, -8.0);
                        p.reflective_curve_to_relative(8.0, 3.58, 8.0, 8.0);
                        p.reflective_curve_to_relative(-3.58, 8.0, -8.0, 8.0);
                        p.close();
                        p.move_to(12.5, 7.0);
                        p.line_to(11.0, 7.0);
                        p.vertical_line_to_relative(6.0);
                        p.line_to_relative(5.25, 3.15);
                        p.line_to_relative(0.75, -1.23);
                        p.line_to_relative(-4.5, -2.67);
                        p.close();
                    });
                })
            })
            .clone()
        }

        /// A keyboard (Compose's internal `Icons.Outlined.Keyboard`).
        pub(crate) fn Keyboard() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("Outlined.Keyboard", false, |b| {
                    material_path(b, |p| {
                        p.move_to(20.0, 7.0);
                        p.vertical_line_to_relative(10.0);
                        p.line_to(4.0, 17.0);
                        p.line_to(4.0, 7.0);
                        p.horizontal_line_to_relative(16.0);
                        p.move_to_relative(0.0, -2.0);
                        p.line_to(4.0, 5.0);
                        p.curve_to_relative(-1.1, 0.0, -1.99, 0.9, -1.99, 2.0);
                        p.line_to(2.0, 17.0);
                        p.curve_to_relative(0.0, 1.1, 0.9, 2.0, 2.0, 2.0);
                        p.horizontal_line_to_relative(16.0);
                        p.curve_to_relative(1.1, 0.0, 2.0, -0.9, 2.0, -2.0);
                        p.line_to(22.0, 7.0);
                        p.curve_to_relative(0.0, -1.1, -0.9, -2.0, -2.0, -2.0);
                        p.close();
                        // (the keys: two by two dp, a row of three above a row of three, the space bar below)
                        p.move_to(11.0, 8.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.close();
                        p.move_to(11.0, 11.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.close();
                        p.move_to(8.0, 8.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.line_to(8.0, 10.0);
                        p.close();
                        p.move_to(8.0, 11.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.line_to(8.0, 13.0);
                        p.close();
                        p.move_to(5.0, 11.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.line_to(5.0, 13.0);
                        p.close();
                        p.move_to(5.0, 8.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.line_to(5.0, 10.0);
                        p.close();
                        p.move_to(8.0, 14.0);
                        p.horizontal_line_to_relative(8.0);
                        p.vertical_line_to_relative(2.0);
                        p.line_to(8.0, 16.0);
                        p.close();
                        p.move_to(14.0, 11.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.close();
                        p.move_to(14.0, 8.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.close();
                        p.move_to(17.0, 11.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.close();
                        p.move_to(17.0, 8.0);
                        p.horizontal_line_to_relative(2.0);
                        p.vertical_line_to_relative(2.0);
                        p.horizontal_line_to_relative(-2.0);
                        p.close();
                    });
                })
            })
            .clone()
        }
        /// A hand swiping up and down, outlined (Compose's internal `Icons.Outlined.SwipeVertical`, new in 1.6: an `ImageVector.Builder` of Material's size with a black non-zero path, as `materialIcon` makes).
        pub(crate) fn SwipeVertical() -> ImageVector {
            static ICON: OnceLock<ImageVector> = OnceLock::new();
            ICON.get_or_init(|| {
                material_icon("swipe_vertical", false, |b| {
                    material_path(b, |p| {
                        p.move_to(2.0, 22.0);
                        p.vertical_line_to(20.5);
                        p.horizontal_line_to(4.03);
                        p.quad_to(2.55, 18.7, 1.78, 16.52);
                        p.reflective_quad_to(1.0, 12.0);
                        p.reflective_quad_to(1.78, 7.47);
                        p.reflective_quad_to(4.03, 3.5);
                        p.horizontal_line_to(2.0);
                        p.vertical_line_to(2.0);
                        p.horizontal_line_to(7.0);
                        p.vertical_line_to(7.0);
                        p.horizontal_line_to(5.5);
                        p.vertical_line_to(4.1);
                        p.quad_to(4.05, 5.75, 3.28, 7.77);
                        p.reflective_quad_to(2.5, 12.0);
                        p.reflective_quad_to_relative(0.78, 4.23);
                        p.reflective_quad_to(5.5, 19.9);
                        p.vertical_line_to(17.0);
                        p.horizontal_line_to(7.0);
                        p.vertical_line_to_relative(5.0);
                        p.horizontal_line_to(2.0);
                        p.close();
                        p.move_to(16.45, 20.83);
                        p.quad_to_relative(-0.57, 0.2, -1.16, 0.19);
                        p.reflective_quad_to(14.15, 20.73);
                        p.line_to(7.6, 17.68);
                        p.line_to_relative(0.45, -1.0);
                        p.quad_to_relative(0.25, -0.5, 0.7, -0.81);
                        p.reflective_quad_to_relative(1.0, -0.36);
                        p.line_to_relative(1.7, -0.13);
                        p.line_to(8.65, 7.7);
                        p.quad_to(8.5, 7.3, 8.68, 6.94);
                        p.reflective_quad_to(9.25, 6.43);
                        p.quad_to_relative(0.4, -0.15, 0.76, 0.02);
                        p.reflective_quad_to_relative(0.51, 0.57);
                        p.line_to_relative(3.7, 10.18);
                        p.line_to_relative(-2.5, 0.18);
                        p.line_to(15.0, 18.9);
                        p.quad_to_relative(0.18, 0.08, 0.38, 0.09);
                        p.reflective_quad_to_relative(0.38, -0.04);
                        p.line_to_relative(3.93, -1.43);
                        p.quad_to_relative(0.78, -0.27, 1.13, -1.04);
                        p.reflective_quad_to_relative(0.07, -1.54);
                        p.line_to(19.5, 11.2);
                        p.quad_to_relative(-0.15, -0.4, 0.03, -0.76);
                        p.quad_to(19.7, 10.07, 20.1, 9.92);
                        p.reflective_quad_to_relative(0.76, 0.03);
                        p.reflective_quad_to_relative(0.51, 0.57);
                        p.line_to_relative(1.38, 3.75);
                        p.quad_to_relative(0.58, 1.58, -0.11, 3.06);
                        p.quad_to_relative(-0.69, 1.49, -2.26, 2.06);
                        p.line_to_relative(-3.93, 1.43);
                        p.close();
                        p.move_to(14.2, 14.2);
                        p.line_to(12.85, 10.43);
                        p.quad_to(12.7, 10.02, 12.88, 9.66);
                        p.reflective_quad_to(13.45, 9.15);
                        p.reflective_quad_to_relative(0.76, 0.03);
                        p.reflective_quad_to_relative(0.51, 0.58);
                        p.line_to(16.1, 13.5);
                        p.line_to_relative(-1.9, 0.7);
                        p.close();
                        p.move_to_relative(2.83, -1.03);
                        p.line_to(16.0, 10.35);
                        p.quad_to(15.85, 9.95, 16.03, 9.59);
                        p.quad_to(16.2, 9.23, 16.6, 9.07);
                        p.reflective_quad_to(17.36, 9.1);
                        p.quad_to_relative(0.36, 0.17, 0.51, 0.57);
                        p.line_to_relative(1.03, 2.8);
                        p.line_to_relative(-1.88, 0.7);
                        p.close();
                        p.move_to_relative(0.2, 2.2);
                        p.close();
                    });
                })
            })
            .clone()
        }
    }
}

/// All Material icons (currently) are 24dp by 24dp, with a viewport size of 24 by 24 (Compose's private
/// `MaterialIconDimension`).
const MaterialIconDimension: f32 = 24.0;

/// An icon of Material's size, `block` adding its paths, drawn mirrored right to left if `auto_mirror` (Compose's
/// private `materialIcon`, both overloads: the one without `autoMirror` is this one's `false`).
fn material_icon(name: &str, auto_mirror: bool, block: impl FnOnce(&mut ImageVectorBuilder)) -> ImageVector {
    let mut builder = ImageVector::Builder(
        name,
        Dp(MaterialIconDimension),
        Dp(MaterialIconDimension),
        MaterialIconDimension,
        MaterialIconDimension,
        Color::Unspecified,
        DefaultTintBlendMode,
        auto_mirror,
    );
    block(&mut builder);
    builder.build()
}

/// A path of what `path_builder` makes, filled black, no stroke (1 px, butt caps, bevel joins, miter 1) (Compose's
/// private `ImageVector.Builder.materialPath`, its defaults: alphas of 1, the default fill type).
fn material_path(builder: &mut ImageVectorBuilder, path_builder: impl FnOnce(&mut PathBuilder)) {
    material_path_with(builder, 1.0, 1.0, DefaultFillType, path_builder);
}

/// [`material_path`] of these alphas and fill type (Compose's `materialPath(fillAlpha, strokeAlpha, pathFillType)`).
fn material_path_with(
    builder: &mut ImageVectorBuilder,
    fill_alpha: f32,
    stroke_alpha: f32,
    path_fill_type: PathFillType,
    path_builder: impl FnOnce(&mut PathBuilder),
) {
    let paints = VectorPath {
        fill: Some(SolidColor(Color::Black)),
        fill_alpha,
        stroke: None,
        stroke_alpha,
        stroke_line_width: 1.0,
        stroke_line_cap: StrokeCap::Butt,
        stroke_line_join: StrokeJoin::Bevel,
        stroke_line_miter: 1.0,
        path_fill_type,
        ..VectorPath::default()
    };
    builder.path_of(paints, path_builder);
}
