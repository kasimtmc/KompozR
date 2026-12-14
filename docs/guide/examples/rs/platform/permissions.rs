use kompoz::prelude::*;

// A photo button that needs the camera: asked for on the first press, a word on why after a no, the app's settings
// after a no for good. As the user comes back from the settings, the status is read again.
#[kompozable]
pub fn PhotoButton() {
    let camera = remember_permission_state(ManifestPermission::CAMERA.to_string());
    let permissions = LocalPermissions.current();
    Column(
        content = {
            let status = camera.status();
            if status.is_granted() {
                Text("Camera ready");
            } else if status.should_show_rationale() {
                Text("The camera takes the photo");
                Button(on_click = { camera.launch_permission_request() }, content = { Text("Ask again") });
            } else if status.is_permanently_denied() {
                Button(
                    on_click = {
                        permissions.open_app_settings();
                    },
                    content = { Text("Open settings") },
                );
            } else {
                Button(on_click = { camera.launch_permission_request() }, content = { Text("Take a photo") });
            }
        },
    );
}
