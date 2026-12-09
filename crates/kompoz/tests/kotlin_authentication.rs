//! (stage 18 D) The authentication prompt, `secureWindow` and the top resumed activity in Kotlin's syntax, over a
//! platform of the test's: what the prompt is asked, what comes of it, a second one while it is up, a coroutine
//! cancelled while it waits.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::authentication::{AuthenticationAnswer, AuthenticationCancel};
use kompoz::ui::platform::PlatformCallbacks;
use kompoz::ui::window::Dialog;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

kompoz! {
    @Kompozable
    fun Vault() {
        val authenticator = LocalAuthenticator.current
        val scope = rememberCoroutineScope()
        var shown by remember { mutableStateOf("kilitli") }
        var waiting by remember { mutableStateOf<Job?>(null) }
        Column {
            Text("kasa: $shown")
            Button(onClick = {
                waiting = scope.launch {
                    val can = authenticator.availability(AllowedAuthenticators.BiometricOrDeviceCredential)
                    if (!can.isAvailable()) {
                        shown = if (can == AuthenticationAvailability.NoneEnrolled) "kayıt yok" else "yok"
                        return@launch
                    }
                    val result = authenticator.authenticate(
                        AuthenticationRequest(title = "Kasa", subtitle = "Notları göster", confirmationRequired = false),
                    )
                    shown = when (result) {
                        is AuthenticationResult.Succeeded -> "açık"
                        is AuthenticationResult.Cancelled -> "vazgeçildi"
                        is AuthenticationResult.Failed -> "olmadı: ${result.reason} ${result.message}"
                    }
                }
            }) { Text("Aç") }
            Button(onClick = {
                scope.launch {
                    val second = authenticator.authenticate(AuthenticationRequest("İkinci"))
                    if (second is AuthenticationResult.Failed) shown = "ikinci: ${second.reason}"
                }
            }) { Text("İkinci") }
            Button(onClick = { waiting?.cancel() }) { Text("Bırak") }
        }
    }

    @Kompozable
    fun Secrets(first: Boolean, dialog: Boolean) {
        val activity = LocalActivity.current
        val top = rememberIsTopResumedActivity()
        var changes by remember { mutableStateOf(0) }
        DisposableEffect(activity) {
            val listener = Consumer { info: TopResumedActivityChangedInfo ->
                if (!info.isTopResumed && !info.isInMultiWindowMode) changes++
            }
            activity?.addOnTopResumedActivityChangedListener(listener)
            onDispose { activity?.removeOnTopResumedActivityChangedListener(listener) }
        }
        Column {
            Text(if (top) "gizli not" else "örtülü")
            Text("ayrılış: $changes çoklu: ${activity?.isInMultiWindowMode}")
            Button(onClick = { activity?.setRecentsScreenshotEnabled(false) }) { Text("Son uygulamalar") }
            if (first) Box(Modifier.size(1.dp).secureWindow())
            if (dialog) Dialog(onDismissRequest = {}) { Text("parola", Modifier.secureWindow()) }
        }
    }
}

/// The platform's prompt, as the test gives it.
#[derive(Default)]
struct FakePrompt {
    availability: Cell<AuthenticationAvailability>,
    asked: RefCell<Vec<AuthenticationRequest>>,
    answer: RefCell<Option<AuthenticationAnswer<AuthenticationResult>>>,
    cancelled: Rc<Cell<u32>>,
    recents: Cell<Option<bool>>,
}

impl PlatformCallbacks for FakePrompt {
    fn authentication_availability(
        &self,
        _: AllowedAuthenticators,
        answer: AuthenticationAnswer<AuthenticationAvailability>,
    ) {
        answer.give(self.availability.get());
    }
    fn authenticate(
        &self,
        request: &AuthenticationRequest,
        answer: AuthenticationAnswer<AuthenticationResult>,
    ) -> Option<AuthenticationCancel> {
        self.asked.borrow_mut().push(request.clone());
        *self.answer.borrow_mut() = Some(answer);
        let cancelled = self.cancelled.clone();
        Some(Box::new(move || cancelled.set(cancelled.get() + 1)))
    }
    fn set_recents_screenshot_enabled(&self, enabled: bool) {
        self.recents.set(Some(enabled));
    }
}

fn the_prompt_is_awaited() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| Vault()));
    let click = |text: &str| {
        rule.on_node_with_text(text).perform_click();
        rule.wait_for_idle();
    };
    let shows = |text: &str| {
        rule.on_node_with_text(&format!("kasa: {text}")).assert_exists();
    };
    click("Aç"); // (a host without a platform: not available)
    shows("yok");

    let prompt = Rc::new(FakePrompt::default());
    rule.host().set_callbacks(prompt.clone());
    prompt.availability.set(AuthenticationAvailability::NoneEnrolled);
    click("Aç");
    shows("kayıt yok");
    assert!(prompt.asked.borrow().is_empty());

    prompt.availability.set(AuthenticationAvailability::Available);
    let answer = |result: AuthenticationResult| {
        prompt.answer.borrow_mut().take().expect("a prompt").give(result);
        rule.wait_for_idle();
    };
    click("Aç");
    shows("kayıt yok");
    {
        let asked = prompt.asked.borrow();
        assert_eq!(asked[0].message(), "Kasa\nNotları göster");
        assert!(!asked[0].confirmation_required);
        assert_eq!(asked[0].allowed_authenticators, AllowedAuthenticators::BiometricOrDeviceCredential);
    }
    click("İkinci"); // (one at a time)
    shows("ikinci: Busy");
    assert_eq!(prompt.asked.borrow().len(), 1);
    answer(AuthenticationResult::Succeeded);
    shows("açık");

    click("Aç");
    answer(AuthenticationResult::Cancelled);
    shows("vazgeçildi");
    click("Aç");
    answer(AuthenticationResult::failed(AuthenticationFailure::Lockout, "çok deneme"));
    shows("olmadı: Lockout çok deneme");
    click("Aç");
    drop(prompt.answer.borrow_mut().take()); // (a platform that lost it)
    rule.wait_for_idle();
    shows("olmadı: Error ");
    assert_eq!(prompt.cancelled.get(), 0);

    // The coroutine cancelled: the prompt taken away; until the platform says it is gone, no other.
    click("Aç");
    click("Bırak");
    assert_eq!(prompt.cancelled.get(), 1);
    click("İkinci");
    shows("ikinci: Busy");
    answer(AuthenticationResult::Cancelled);
    click("Aç");
    answer(AuthenticationResult::Succeeded);
    shows("açık");
}

fn a_window_is_secure_while_any_content_is() {
    let (first, dialog) = (mutable_state_of(false), mutable_state_of(false));
    let (f, d) = (first.clone(), dialog.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || Secrets(f.get(), d.get())));
    let secure = |a: bool, b: bool| {
        first.set(a);
        dialog.set(b);
        rule.wait_for_idle();
        rule.host().secure_window()
    };
    assert!(!secure(false, false));
    assert!(secure(true, false));
    assert!(secure(true, true));
    assert!(secure(false, true)); // (a dialog's content alone)
    assert!(!secure(false, false));
}

fn the_top_resumed_activity_is_told() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| Secrets(false, false)));
    let platform = Rc::new(FakePrompt::default());
    rule.host().set_callbacks(platform.clone());
    let told = |top: bool, multi_window: bool| {
        rule.host().set_top_resumed_activity(top, multi_window);
        rule.wait_for_idle();
    };
    rule.on_node_with_text("gizli not").assert_exists();
    rule.on_node_with_text("ayrılış: 0 çoklu: false").assert_exists();
    told(false, false);
    rule.on_node_with_text("örtülü").assert_exists();
    rule.on_node_with_text("ayrılış: 1 çoklu: false").assert_exists();
    told(true, true);
    told(false, true); // (another window of the split screen has the focus)
    rule.on_node_with_text("ayrılış: 1 çoklu: true").assert_exists();
    rule.on_node_with_text("Son uygulamalar").perform_click();
    assert_eq!(platform.recents.get(), Some(false));
}

tests!(the_prompt_is_awaited, a_window_is_secure_while_any_content_is, the_top_resumed_activity_is_told);
