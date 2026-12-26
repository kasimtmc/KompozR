//! Compose's `AnimatedImageVector.animatedVectorResource(id)` (AnimatedVectorResources.android.kt) on KompozR's
//! resources (kompoz-resources, CMP's model): an `<animated-vector>` drawable resource read for the composition's
//! environment, the drawables it refers to (`@drawable/name`) those of its own `Res` (picked for the same
//! environment), the framework's interpolators built in; read once while the resource, the reader and the
//! environment stay.

use crate::vector::{AnimatedImageVector, ResourceReference, XmlResourceError, XmlResources};
use kompoz_graphics::Density;
use kompoz_resources::{
    DrawableResource, LocalResourceReader, ResourceEnvironment, ResourceReader, drawable_of_package,
    remember_resource_environment, run_blocking,
};
use kompoz_runtime::{kompozable, remember_keyed};
use kompoz_ui::platform::LocalDensity;

/// The text of a drawable of the resources `path` is one of, for `environment`.
fn drawable_text(
    path: &str,
    name: &str,
    reader: &dyn ResourceReader,
    environment: &ResourceEnvironment,
) -> Option<String> {
    let drawable = drawable_of_package(path, name)?;
    let item = drawable.get_resource_item_by_environment(environment).ok()?;
    let bytes = run_blocking(reader.read(&item.path)).ok()?;
    String::from_utf8(bytes).ok()
}

/// The resources an animated vector's references are looked up in: its own `Res`' drawables, at a density.
struct DrawableResources<F> {
    resolve: F,
    density: Density,
}

impl<F: Fn(&ResourceReference) -> Option<String>> XmlResources for DrawableResources<F> {
    fn resolve(&self, reference: &ResourceReference) -> Option<String> {
        (self.resolve)(reference)
    }
    fn density(&self) -> Density {
        self.density
    }
}

/// `resource`'s animated vector read for `environment` through `reader`: its file, then what it refers to; its
/// drawable's sizes in px at `density` (as `painterResource` reads a vector drawable at `LocalDensity`'s).
pub fn load_animated_vector_resource(
    resource: &DrawableResource,
    reader: &dyn ResourceReader,
    environment: &ResourceEnvironment,
    density: Density,
) -> Result<AnimatedImageVector, XmlResourceError> {
    let not_found = |m: String| XmlResourceError { exception: "NotFoundException", message: m };
    let item = resource.get_resource_item_by_environment(environment).map_err(|e| not_found(e.to_string()))?;
    let path = item.path.clone();
    let bytes = run_blocking(reader.read(&path)).map_err(|e| not_found(e.to_string()))?;
    let xml = String::from_utf8(bytes).map_err(|_| XmlResourceError {
        exception: "XmlPullParserException",
        message: format!("{path} isn't UTF-8"),
    })?;
    let resources = |r: &ResourceReference| -> Option<String> {
        if r.package.is_some() || r.is_theme_attribute || r.r#type != "drawable" {
            return None;
        }
        drawable_text(&path, &r.name, reader, environment)
    };
    AnimatedImageVector::from_animated_vector_xml_with(&xml, &DrawableResources { resolve: resources, density })
}

/// An animated vector drawable resource, read for the composition's environment (Compose's
/// `AnimatedImageVector.animatedVectorResource(@DrawableRes id)`, here of a `DrawableResource` of a generated
/// `Res`), kept while it, the reader, the environment and the density stay. Panics if it can't be read (Compose's exception).
///
/// Kotlin: `AnimatedImageVector.animatedVectorResource(resource: DrawableResource): AnimatedImageVector`
#[kompozable]
pub fn animated_vector_resource(resource: DrawableResource) -> AnimatedImageVector {
    let reader = LocalResourceReader.current();
    let environment = remember_resource_environment();
    let density = LocalDensity.current();
    remember_keyed((resource.clone(), reader.clone(), environment.clone(), density), move || {
        load_animated_vector_resource(&resource, &*reader, &environment, density).unwrap_or_else(|e| panic!("{e}"))
    })
}
