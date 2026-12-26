//! Vector images, as Compose's `androidx.compose.ui.graphics.vector`: path data ([`PathNode`]s, SVG path data's
//! commands), read from SVG path data by a [`PathParser`] ([`add_path_nodes`]), made by calls ([`PathBuilder`],
//! [`PathData`]), turned into a [`Path`](crate::Path) ([`to_path`]) and morphed from one list into another
//! ([`lerp_path_nodes`]); vectors of paths and groups ([`ImageVector`], built by an [`ImageVectorBuilder`]).
//! Android vector drawables are read into them by kompoz-resources (`decode_to_image_vector`, `vectorResource`;
//! animation-graphics' animated vectors through the same reader); animated ones are animation-graphics'
//! (kompoz-animation-graphics' AnimatedImageVector), as Compose's.

mod builder;
mod image_vector;
mod node;
mod parser;
mod to_path;

pub use builder::{PathBuilder, PathData, PathData_async};
pub use image_vector::{
    DefaultFillType, DefaultGroupName, DefaultPathName, DefaultPivotX, DefaultPivotY, DefaultRotation, DefaultScaleX,
    DefaultScaleY, DefaultStrokeLineCap, DefaultStrokeLineJoin, DefaultStrokeLineMiter, DefaultStrokeLineWidth,
    DefaultTintBlendMode, DefaultTintColor, DefaultTranslationX, DefaultTranslationY, DefaultTrimPathEnd,
    DefaultTrimPathOffset, DefaultTrimPathStart, ImageVector, ImageVectorBuilder, VectorGroup, VectorNode, VectorPath,
    tintable_with_alpha_mask,
};
pub use node::{EmptyPath, PathNode, can_morph, lerp_path_nodes};
pub use parser::{PathParser, add_path_nodes};
pub use to_path::{to_path, to_path_into};
