use kompoz::prelude::*;
use kompoz::ui::configuration::Context;

// Another app's local API on Android (Konrul's): one JSON request in a content provider call's arg, its JSON answer
// in the bundle's "response" — called off the UI thread, as a provider may take seconds to answer. None when the app
// isn't installed or doesn't let this one call (the call's error).
pub async fn konrul_request(context: &Context, method: &str) -> Option<JsonObject> {
    let line = build_json_object(|o| {
        o.put("id", 1);
        o.put("method", method);
    })
    .to_string();
    let resolver = context.content_resolver();
    let response = with_context_background(Dispatchers::IO, move || async move {
        let uri = Uri::parse("content://com.plyg.airlink.api");
        let answer = resolver.try_call(&uri, "request", Some(&line), None).ok().flatten();
        answer.and_then(|a| a.get_string("response"))
    })
    .await?;
    Json.try_parse_to_json_element(&response).ok().map(|e| e.json_object())
}

#[kompozable]
pub fn KonrulStatus() {
    let context = LocalContext.current();
    let status = remember(|| mutable_state_of("Asking Konrul…".to_string()));
    let s = status.clone();
    LaunchedEffect(context.clone(), async move {
        let answer = konrul_request(&context, "status").await;
        s.set(
            answer
                .and_then(|a| a.get("result"))
                .map(|r| r.json_primitive().content())
                .unwrap_or_else(|| "Konrul isn't there".into()),
        );
    });
    Text(status.get());
}
