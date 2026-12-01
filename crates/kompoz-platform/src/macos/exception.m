// Objective-C exceptions caught before they reach Rust (macos/exception.rs; built by build.rs: manual reference
// counting, -fobjc-exceptions). Rust can't catch them: one that unwinds to a Rust `catch_unwind` aborts the process
// ("Rust cannot catch foreign exceptions"), whatever threw it. No headers: `id` is the language's own and the
// runtime's retain is declared here, so the build needs no SDK.

id objc_retain(id value);

// Calls `body(context)`. An Objective-C exception thrown out of it is caught and returned retained (the caller
// releases it); nil where `body` returned. A Rust panic passes through: `@catch (id)` takes Objective-C exceptions
// only.
id kompoz_objc_try(void (*body)(void *), void *context) {
    @try {
        body(context);
    } @catch (id exception) {
        return objc_retain(exception);
    }
    return (id)0;
}
