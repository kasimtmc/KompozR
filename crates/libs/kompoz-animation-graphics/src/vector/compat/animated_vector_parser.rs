//! `<animated-vector>` read (Compose's XmlAnimatedVectorParser.android.kt): its drawable and its `<target>`s, each
//! the name of a group or path and its animation.

use super::resources::{AttrDef, Resources, XmlResourceError, attrs};
use super::xml::{AAPT_NS, ANDROID_NS, XmlEvent, XmlPullParser};
use crate::res::animator_resources::load_animator_resource;
use crate::vector::animated_image_vector::{AnimatedImageVector, AnimatedVectorTarget};
use kompoz_graphics::ImageVector;
use kompoz_resources::vector::element_to_android_image_vector;
use kompoz_resources::vector::xmldom::{Element, parse_xml};

const TagAnimatedVector: &str = "animated-vector";
const TagAnimatedVectorTarget: &str = "target";

const STYLEABLE_ANIMATED_VECTOR_DRAWABLE: &[&AttrDef] = &[&attrs::DRAWABLE];
const STYLEABLE_ANIMATED_VECTOR_DRAWABLE_DRAWABLE: usize = 0;
const STYLEABLE_ANIMATED_VECTOR_DRAWABLE_TARGET: &[&AttrDef] = &[&attrs::NAME, &attrs::ANIMATION];
const STYLEABLE_ANIMATED_VECTOR_DRAWABLE_TARGET_ANIMATION: usize = 1;
const STYLEABLE_ANIMATED_VECTOR_DRAWABLE_TARGET_NAME: usize = 0;

/// Android's "Resource ID #0x0" (a reference that isn't there).
fn no_resource() -> XmlResourceError {
    XmlResourceError::new("NotFoundException", "Resource ID #0x0")
}

/// Compose's `parseAnimatedVectorTarget`: a `<target>`'s name (empty if it has none) and its animation's animator.
fn parse_animated_vector_target(
    parser: &XmlPullParser,
    res: Resources,
) -> Result<AnimatedVectorTarget, XmlResourceError> {
    let a = res.obtain_attributes(parser, STYLEABLE_ANIMATED_VECTOR_DRAWABLE_TARGET)?;
    let name = a.get_string(STYLEABLE_ANIMATED_VECTOR_DRAWABLE_TARGET_NAME).unwrap_or_default();
    let animation = a.get_resource_id(STYLEABLE_ANIMATED_VECTOR_DRAWABLE_TARGET_ANIMATION).ok_or_else(no_resource)?;
    Ok(AnimatedVectorTarget { name, animator: load_animator_resource(res, &animation)? })
}

/// Compose's `parseAnimatedImageVector`: the element the parser is at (its tag isn't checked, as Compose's) read as
/// an animated vector: its targets, then its drawable (Compose's `ImageVector.vectorResource`; KompozR's one reader
/// of vector drawables, the resources' (`painterResource`'s), its color references looked up the same way).
pub(crate) fn parse_animated_image_vector(
    parser: &mut XmlPullParser,
    res: Resources,
) -> Result<AnimatedImageVector, XmlResourceError> {
    let a = res.obtain_attributes(parser, STYLEABLE_ANIMATED_VECTOR_DRAWABLE)?;
    let drawable = a.get_resource_id(STYLEABLE_ANIMATED_VECTOR_DRAWABLE_DRAWABLE);
    let mut targets = Vec::new();
    parser.for_each_child_of(TagAnimatedVector, |p| {
        if p.event_type() == XmlEvent::StartTag && p.name() == TagAnimatedVectorTarget {
            targets.push(parse_animated_vector_target(p, res)?);
        }
        Ok(())
    })?;
    let drawable = drawable.ok_or_else(no_resource)?;
    let text = res.xml_text(&drawable)?;
    let image_vector = read_vector(&text, res)?;
    Ok(AnimatedImageVector::new(image_vector, targets))
}

/// The drawable's `<vector>` (its root, or an inline `<aapt:attr>`'s element) read by the resources' reader of
/// vector drawables as Android's resources read it, at the resources' density, its color references resolved by
/// them. The text is read in the
/// scope of the `android:` and `aapt:` namespaces (an inline drawable's text is cut from a document declaring them,
/// and Android's resource compiler binds them where a file doesn't).
fn read_vector(text: &str, res: Resources) -> Result<ImageVector, XmlResourceError> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text).trim_start();
    let body = match body.strip_prefix("<?xml") {
        Some(rest) => rest.split_once("?>").map_or("", |(_, after)| after),
        None => body,
    };
    let wrapped =
        format!("<kompoz-drawable xmlns:android=\"{ANDROID_NS}\" xmlns:aapt=\"{AAPT_NS}\">{body}</kompoz-drawable>");
    let malformed = |m: String| XmlResourceError::new("XmlPullParserException", m);
    let root = parse_xml(&wrapped).map_err(|e| malformed(e.to_string()))?;
    fn find_vector(e: &Element) -> Option<&Element> {
        if e.node_name == "vector" {
            return Some(e);
        }
        e.child_elements().find_map(find_vector)
    }
    let vector = find_vector(&root).ok_or_else(|| malformed("the drawable isn't a <vector>".into()))?;
    let references = |reference: &str| res.color_of_reference(reference);
    element_to_android_image_vector(vector, res.app.density(), &references).map_err(|e| match e {
        kompoz_resources::VectorParseError::Xml(x) => malformed(x.to_string()),
        kompoz_resources::VectorParseError::Value(m) => {
            let (exception, message) = m.split_once(": ").unwrap_or(("IllegalArgumentException", m.as_str()));
            let exception = match exception {
                "NumberFormatException" => "NumberFormatException",
                "UnsupportedOperationException" => "UnsupportedOperationException",
                "XmlPullParserException" => "XmlPullParserException",
                _ => "IllegalArgumentException",
            };
            let message = if exception == "IllegalArgumentException" { m.as_str() } else { message };
            XmlResourceError::new(exception, message)
        }
    })
}
