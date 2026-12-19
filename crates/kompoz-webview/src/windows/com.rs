//! WebView2's COM interfaces as the engine uses them, declared with windows-core's `#[interface]` (the `windows`
//! crate has no WebView2 bindings): each in its vtable's order, with its IID, as the WebView2 SDK's `WebView2.h`
//! (1.0.4370.26) declares it — every method up to the last one used, those not used kept for their slots —, their interface
//! pointers as raw pointers (wrapped by the caller: `from_raw` for what is handed over, `from_raw_borrowed` for what
//! is lent), the handlers the engine implements (`Invoke`) likewise.

#![allow(unsafe_code, non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]

use ::windows::Win32::Foundation::{HWND, POINT, RECT};
use ::windows_core::{BOOL, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR, interface};
use std::ffi::c_void;

/// An event handler's registration (WinRT's `EventRegistrationToken`), what removes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventRegistrationToken {
    pub value: i64,
}

/// A color as WebView2 takes it (`COREWEBVIEW2_COLOR`: alpha first).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// `COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED`: a navigation stopped (by a newer one, by `Stop`, by its
/// NavigationStarting's `Cancel`) — no error of the page's.
pub const WEB_ERROR_STATUS_OPERATION_CANCELED: i32 = 14;
/// `COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL`.
pub const WEB_RESOURCE_CONTEXT_ALL: i32 = 0;
/// `COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC`.
pub const MOVE_FOCUS_REASON_PROGRAMMATIC: i32 = 0;
/// `COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS`: the bounds in the window's pixels, the page's scale the
/// rasterization scale alone.
pub const BOUNDS_MODE_USE_RAW_PIXELS: i32 = 0;
/// `COREWEBVIEW2_MOUSE_EVENT_KIND_*`: the window messages' numbers.
pub const MOUSE_HORIZONTAL_WHEEL: i32 = 0x020E;
pub const MOUSE_LEFT_DOUBLE_CLICK: i32 = 0x0203;
pub const MOUSE_LEFT_DOWN: i32 = 0x0201;
pub const MOUSE_LEFT_UP: i32 = 0x0202;
pub const MOUSE_LEAVE: i32 = 0x02A3;
pub const MOUSE_MIDDLE_DOUBLE_CLICK: i32 = 0x0209;
pub const MOUSE_MIDDLE_DOWN: i32 = 0x0207;
pub const MOUSE_MIDDLE_UP: i32 = 0x0208;
pub const MOUSE_MOVE: i32 = 0x0200;
pub const MOUSE_RIGHT_DOUBLE_CLICK: i32 = 0x0206;
pub const MOUSE_RIGHT_DOWN: i32 = 0x0204;
pub const MOUSE_RIGHT_UP: i32 = 0x0205;
pub const MOUSE_WHEEL: i32 = 0x020A;
pub const MOUSE_X_DOUBLE_CLICK: i32 = 0x020D;
pub const MOUSE_X_DOWN: i32 = 0x020B;
pub const MOUSE_X_UP: i32 = 0x020C;
/// `COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_*`: the `MK_` flags.
pub const KEYS_LEFT_BUTTON: i32 = 0x1;
pub const KEYS_RIGHT_BUTTON: i32 = 0x2;
pub const KEYS_SHIFT: i32 = 0x4;
pub const KEYS_CONTROL: i32 = 0x8;
pub const KEYS_MIDDLE_BUTTON: i32 = 0x10;
pub const KEYS_X_BUTTON1: i32 = 0x20;
pub const KEYS_X_BUTTON2: i32 = 0x40;
/// `COREWEBVIEW2_COOKIE_SAME_SITE_KIND_{NONE, LAX, STRICT}`.
pub const COOKIE_SAME_SITE_NONE: i32 = 0;
pub const COOKIE_SAME_SITE_LAX: i32 = 1;
pub const COOKIE_SAME_SITE_STRICT: i32 = 2;

#[interface("B96D755E-0319-4E92-A296-23436F46A1FC")]
pub unsafe trait ICoreWebView2Environment: IUnknown {
    pub fn CreateCoreWebView2Controller(&self, parent_window: HWND, handler: *mut c_void) -> HRESULT;
    pub fn CreateWebResourceResponse(
        &self,
        content: *mut c_void,
        status_code: i32,
        reason_phrase: PCWSTR,
        headers: PCWSTR,
        response: *mut *mut c_void,
    ) -> HRESULT;
    pub fn get_BrowserVersionString(&self, version_info: *mut PWSTR) -> HRESULT;
    pub fn add_NewBrowserVersionAvailable(
        &self,
        event_handler: *mut c_void,
        token: *mut EventRegistrationToken,
    ) -> HRESULT;
    pub fn remove_NewBrowserVersionAvailable(&self, token: EventRegistrationToken) -> HRESULT;
}

#[interface("41F3632B-5EF4-404F-AD82-2D606C5A9A21")]
pub unsafe trait ICoreWebView2Environment2: ICoreWebView2Environment {
    pub fn CreateWebResourceRequest(
        &self,
        uri: PCWSTR,
        method: PCWSTR,
        post_data: *mut c_void,
        headers: PCWSTR,
        value: *mut *mut c_void,
    ) -> HRESULT;
}

#[interface("80A22AE3-BE7C-4CE2-AFE1-5A50056CDEEB")]
pub unsafe trait ICoreWebView2Environment3: ICoreWebView2Environment2 {
    pub fn CreateCoreWebView2CompositionController(&self, parent_window: HWND, handler: *mut c_void) -> HRESULT;
}

#[interface("4D00C0D1-9434-4EB6-8078-8697A560334F")]
pub unsafe trait ICoreWebView2Controller: IUnknown {
    pub fn get_IsVisible(&self, is_visible: *mut BOOL) -> HRESULT;
    pub fn put_IsVisible(&self, is_visible: BOOL) -> HRESULT;
    pub fn get_Bounds(&self, bounds: *mut RECT) -> HRESULT;
    pub fn put_Bounds(&self, bounds: RECT) -> HRESULT;
    pub fn get_ZoomFactor(&self, zoom_factor: *mut f64) -> HRESULT;
    pub fn put_ZoomFactor(&self, zoom_factor: f64) -> HRESULT;
    pub fn add_ZoomFactorChanged(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_ZoomFactorChanged(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn SetBoundsAndZoomFactor(&self, bounds: RECT, zoom_factor: f64) -> HRESULT;
    pub fn MoveFocus(&self, reason: i32) -> HRESULT;
    pub fn add_MoveFocusRequested(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_MoveFocusRequested(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_GotFocus(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_GotFocus(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_LostFocus(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_LostFocus(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_AcceleratorKeyPressed(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_AcceleratorKeyPressed(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn get_ParentWindow(&self, parent_window: *mut HWND) -> HRESULT;
    pub fn put_ParentWindow(&self, parent_window: HWND) -> HRESULT;
    pub fn NotifyParentWindowPositionChanged(&self) -> HRESULT;
    pub fn Close(&self) -> HRESULT;
    pub fn get_CoreWebView2(&self, core_web_view2: *mut *mut c_void) -> HRESULT;
}

#[interface("C979903E-D4CA-4228-92EB-47EE3FA96EAB")]
pub unsafe trait ICoreWebView2Controller2: ICoreWebView2Controller {
    pub fn get_DefaultBackgroundColor(&self, value: *mut Color) -> HRESULT;
    pub fn put_DefaultBackgroundColor(&self, value: Color) -> HRESULT;
}

#[interface("F9614724-5D2B-41DC-AEF7-73D62B51543B")]
pub unsafe trait ICoreWebView2Controller3: ICoreWebView2Controller2 {
    pub fn get_RasterizationScale(&self, scale: *mut f64) -> HRESULT;
    pub fn put_RasterizationScale(&self, scale: f64) -> HRESULT;
    pub fn get_ShouldDetectMonitorScaleChanges(&self, value: *mut BOOL) -> HRESULT;
    pub fn put_ShouldDetectMonitorScaleChanges(&self, value: BOOL) -> HRESULT;
    pub fn add_RasterizationScaleChanged(
        &self,
        event_handler: *mut c_void,
        token: *mut EventRegistrationToken,
    ) -> HRESULT;
    pub fn remove_RasterizationScaleChanged(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn get_BoundsMode(&self, bounds_mode: *mut i32) -> HRESULT;
    pub fn put_BoundsMode(&self, bounds_mode: i32) -> HRESULT;
}

/// The controller of a WebView hosted in a visual (no window of its own shown): the visual it draws into, the mouse
/// sent to it, the cursor it asks for.
#[interface("3DF9B733-B9AE-4A15-86B4-EB9EE9826469")]
pub unsafe trait ICoreWebView2CompositionController: IUnknown {
    pub fn get_RootVisualTarget(&self, target: *mut *mut c_void) -> HRESULT;
    pub fn put_RootVisualTarget(&self, target: *mut c_void) -> HRESULT;
    pub fn SendMouseInput(&self, event_kind: i32, virtual_keys: i32, mouse_data: u32, point: POINT) -> HRESULT;
    pub fn SendPointerInput(&self, event_kind: i32, pointer_info: *mut c_void) -> HRESULT;
    pub fn get_Cursor(&self, cursor: *mut *mut c_void) -> HRESULT;
    pub fn get_SystemCursorId(&self, system_cursor_id: *mut u32) -> HRESULT;
    pub fn add_CursorChanged(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_CursorChanged(&self, token: EventRegistrationToken) -> HRESULT;
}

#[interface("76ECEACB-0462-4D94-AC83-423A6793775E")]
pub unsafe trait ICoreWebView2: IUnknown {
    pub fn get_Settings(&self, settings: *mut *mut c_void) -> HRESULT;
    pub fn get_Source(&self, uri: *mut PWSTR) -> HRESULT;
    pub fn Navigate(&self, uri: PCWSTR) -> HRESULT;
    pub fn NavigateToString(&self, html_content: PCWSTR) -> HRESULT;
    pub fn add_NavigationStarting(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_NavigationStarting(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_ContentLoading(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_ContentLoading(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_SourceChanged(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_SourceChanged(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_HistoryChanged(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_HistoryChanged(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_NavigationCompleted(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_NavigationCompleted(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_FrameNavigationStarting(
        &self,
        event_handler: *mut c_void,
        token: *mut EventRegistrationToken,
    ) -> HRESULT;
    pub fn remove_FrameNavigationStarting(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_FrameNavigationCompleted(
        &self,
        event_handler: *mut c_void,
        token: *mut EventRegistrationToken,
    ) -> HRESULT;
    pub fn remove_FrameNavigationCompleted(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_ScriptDialogOpening(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_ScriptDialogOpening(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_PermissionRequested(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_PermissionRequested(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_ProcessFailed(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_ProcessFailed(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn AddScriptToExecuteOnDocumentCreated(&self, java_script: PCWSTR, handler: *mut c_void) -> HRESULT;
    pub fn RemoveScriptToExecuteOnDocumentCreated(&self, id: PCWSTR) -> HRESULT;
    pub fn ExecuteScript(&self, java_script: PCWSTR, handler: *mut c_void) -> HRESULT;
    pub fn CapturePreview(&self, image_format: i32, image_stream: *mut c_void, handler: *mut c_void) -> HRESULT;
    pub fn Reload(&self) -> HRESULT;
    pub fn PostWebMessageAsJson(&self, web_message_as_json: PCWSTR) -> HRESULT;
    pub fn PostWebMessageAsString(&self, web_message_as_string: PCWSTR) -> HRESULT;
    pub fn add_WebMessageReceived(&self, handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_WebMessageReceived(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn CallDevToolsProtocolMethod(
        &self,
        method_name: PCWSTR,
        parameters_as_json: PCWSTR,
        handler: *mut c_void,
    ) -> HRESULT;
    pub fn get_BrowserProcessId(&self, value: *mut u32) -> HRESULT;
    pub fn get_CanGoBack(&self, can_go_back: *mut BOOL) -> HRESULT;
    pub fn get_CanGoForward(&self, can_go_forward: *mut BOOL) -> HRESULT;
    pub fn GoBack(&self) -> HRESULT;
    pub fn GoForward(&self) -> HRESULT;
    pub fn GetDevToolsProtocolEventReceiver(&self, event_name: PCWSTR, receiver: *mut *mut c_void) -> HRESULT;
    pub fn Stop(&self) -> HRESULT;
    pub fn add_NewWindowRequested(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_NewWindowRequested(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn add_DocumentTitleChanged(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_DocumentTitleChanged(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn get_DocumentTitle(&self, title: *mut PWSTR) -> HRESULT;
    pub fn AddHostObjectToScript(&self, name: PCWSTR, object: *mut c_void) -> HRESULT;
    pub fn RemoveHostObjectFromScript(&self, name: PCWSTR) -> HRESULT;
    pub fn OpenDevToolsWindow(&self) -> HRESULT;
    pub fn add_ContainsFullScreenElementChanged(
        &self,
        event_handler: *mut c_void,
        token: *mut EventRegistrationToken,
    ) -> HRESULT;
    pub fn remove_ContainsFullScreenElementChanged(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn get_ContainsFullScreenElement(&self, contains_full_screen_element: *mut BOOL) -> HRESULT;
    pub fn add_WebResourceRequested(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_WebResourceRequested(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn AddWebResourceRequestedFilter(&self, uri: PCWSTR, resource_context: i32) -> HRESULT;
    pub fn RemoveWebResourceRequestedFilter(&self, uri: PCWSTR, resource_context: i32) -> HRESULT;
    pub fn add_WindowCloseRequested(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_WindowCloseRequested(&self, token: EventRegistrationToken) -> HRESULT;
}

#[interface("9E8F0CF8-E670-4B5E-B2BC-73E061E3184C")]
pub unsafe trait ICoreWebView2_2: ICoreWebView2 {
    pub fn add_WebResourceResponseReceived(
        &self,
        event_handler: *mut c_void,
        token: *mut EventRegistrationToken,
    ) -> HRESULT;
    pub fn remove_WebResourceResponseReceived(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn NavigateWithWebResourceRequest(&self, request: *mut c_void) -> HRESULT;
    pub fn add_DOMContentLoaded(&self, event_handler: *mut c_void, token: *mut EventRegistrationToken) -> HRESULT;
    pub fn remove_DOMContentLoaded(&self, token: EventRegistrationToken) -> HRESULT;
    pub fn get_CookieManager(&self, cookie_manager: *mut *mut c_void) -> HRESULT;
    pub fn get_Environment(&self, environment: *mut *mut c_void) -> HRESULT;
}

#[interface("E562E4F0-D7FA-43AC-8D71-C05150499F00")]
pub unsafe trait ICoreWebView2Settings: IUnknown {
    pub fn get_IsScriptEnabled(&self, is_script_enabled: *mut BOOL) -> HRESULT;
    pub fn put_IsScriptEnabled(&self, is_script_enabled: BOOL) -> HRESULT;
    pub fn get_IsWebMessageEnabled(&self, is_web_message_enabled: *mut BOOL) -> HRESULT;
    pub fn put_IsWebMessageEnabled(&self, is_web_message_enabled: BOOL) -> HRESULT;
    pub fn get_AreDefaultScriptDialogsEnabled(&self, are_default_script_dialogs_enabled: *mut BOOL) -> HRESULT;
    pub fn put_AreDefaultScriptDialogsEnabled(&self, are_default_script_dialogs_enabled: BOOL) -> HRESULT;
    pub fn get_IsStatusBarEnabled(&self, is_status_bar_enabled: *mut BOOL) -> HRESULT;
    pub fn put_IsStatusBarEnabled(&self, is_status_bar_enabled: BOOL) -> HRESULT;
    pub fn get_AreDevToolsEnabled(&self, are_dev_tools_enabled: *mut BOOL) -> HRESULT;
    pub fn put_AreDevToolsEnabled(&self, are_dev_tools_enabled: BOOL) -> HRESULT;
    pub fn get_AreDefaultContextMenusEnabled(&self, enabled: *mut BOOL) -> HRESULT;
    pub fn put_AreDefaultContextMenusEnabled(&self, enabled: BOOL) -> HRESULT;
    pub fn get_AreHostObjectsAllowed(&self, allowed: *mut BOOL) -> HRESULT;
    pub fn put_AreHostObjectsAllowed(&self, allowed: BOOL) -> HRESULT;
    pub fn get_IsZoomControlEnabled(&self, enabled: *mut BOOL) -> HRESULT;
    pub fn put_IsZoomControlEnabled(&self, enabled: BOOL) -> HRESULT;
    pub fn get_IsBuiltInErrorPageEnabled(&self, enabled: *mut BOOL) -> HRESULT;
    pub fn put_IsBuiltInErrorPageEnabled(&self, enabled: BOOL) -> HRESULT;
}

#[interface("EE9A0F68-F46C-4E32-AC23-EF8CAC224D2A")]
pub unsafe trait ICoreWebView2Settings2: ICoreWebView2Settings {
    pub fn get_UserAgent(&self, value: *mut PWSTR) -> HRESULT;
    pub fn put_UserAgent(&self, value: PCWSTR) -> HRESULT;
}

#[interface("177CD9E7-B6F5-451A-94A0-5D7A3A4C4141")]
pub unsafe trait ICoreWebView2CookieManager: IUnknown {
    pub fn CreateCookie(
        &self,
        name: PCWSTR,
        value: PCWSTR,
        domain: PCWSTR,
        path: PCWSTR,
        cookie: *mut *mut c_void,
    ) -> HRESULT;
    pub fn CopyCookie(&self, cookie_param: *mut c_void, cookie: *mut *mut c_void) -> HRESULT;
    pub fn GetCookies(&self, uri: PCWSTR, handler: *mut c_void) -> HRESULT;
    pub fn AddOrUpdateCookie(&self, cookie: *mut c_void) -> HRESULT;
    pub fn DeleteCookie(&self, cookie: *mut c_void) -> HRESULT;
    pub fn DeleteCookies(&self, name: PCWSTR, uri: PCWSTR) -> HRESULT;
    pub fn DeleteCookiesWithDomainAndPath(&self, name: PCWSTR, domain: PCWSTR, path: PCWSTR) -> HRESULT;
    pub fn DeleteAllCookies(&self) -> HRESULT;
}

#[interface("AD26D6BE-1486-43E6-BF87-A2034006CA21")]
pub unsafe trait ICoreWebView2Cookie: IUnknown {
    pub fn get_Name(&self, name: *mut PWSTR) -> HRESULT;
    pub fn get_Value(&self, value: *mut PWSTR) -> HRESULT;
    pub fn put_Value(&self, value: PCWSTR) -> HRESULT;
    pub fn get_Domain(&self, domain: *mut PWSTR) -> HRESULT;
    pub fn get_Path(&self, path: *mut PWSTR) -> HRESULT;
    pub fn get_Expires(&self, expires: *mut f64) -> HRESULT;
    pub fn put_Expires(&self, expires: f64) -> HRESULT;
    pub fn get_IsHttpOnly(&self, is_http_only: *mut BOOL) -> HRESULT;
    pub fn put_IsHttpOnly(&self, is_http_only: BOOL) -> HRESULT;
    pub fn get_SameSite(&self, same_site: *mut i32) -> HRESULT;
    pub fn put_SameSite(&self, same_site: i32) -> HRESULT;
    pub fn get_IsSecure(&self, is_secure: *mut BOOL) -> HRESULT;
    pub fn put_IsSecure(&self, is_secure: BOOL) -> HRESULT;
    pub fn get_IsSession(&self, is_session: *mut BOOL) -> HRESULT;
}

#[interface("F7F6F714-5D2A-43C6-9503-346ECE02D186")]
pub unsafe trait ICoreWebView2CookieList: IUnknown {
    pub fn get_Count(&self, value: *mut u32) -> HRESULT;
    pub fn GetValueAtIndex(&self, index: u32, value: *mut *mut c_void) -> HRESULT;
}

#[interface("5B495469-E119-438A-9B18-7604F25F2E49")]
pub unsafe trait ICoreWebView2NavigationStartingEventArgs: IUnknown {
    pub fn get_Uri(&self, uri: *mut PWSTR) -> HRESULT;
    pub fn get_IsUserInitiated(&self, is_user_initiated: *mut BOOL) -> HRESULT;
    pub fn get_IsRedirected(&self, is_redirected: *mut BOOL) -> HRESULT;
    pub fn get_RequestHeaders(&self, request_headers: *mut *mut c_void) -> HRESULT;
    pub fn get_Cancel(&self, cancel: *mut BOOL) -> HRESULT;
    pub fn put_Cancel(&self, cancel: BOOL) -> HRESULT;
    pub fn get_NavigationId(&self, navigation_id: *mut u64) -> HRESULT;
}

#[interface("E86CAC0E-5523-465C-B536-8FB9FC8C8C60")]
pub unsafe trait ICoreWebView2HttpRequestHeaders: IUnknown {
    pub fn GetHeader(&self, name: PCWSTR, value: *mut PWSTR) -> HRESULT;
    pub fn GetHeaders(&self, name: PCWSTR, value: *mut *mut c_void) -> HRESULT;
    pub fn Contains(&self, name: PCWSTR, value: *mut BOOL) -> HRESULT;
    pub fn SetHeader(&self, name: PCWSTR, value: PCWSTR) -> HRESULT;
    pub fn RemoveHeader(&self, name: PCWSTR) -> HRESULT;
    pub fn GetIterator(&self, value: *mut *mut c_void) -> HRESULT;
}

#[interface("0702FC30-F43B-47BB-AB52-A42CB552AD9F")]
pub unsafe trait ICoreWebView2HttpHeadersCollectionIterator: IUnknown {
    pub fn GetCurrentHeader(&self, name: *mut PWSTR, value: *mut PWSTR) -> HRESULT;
    pub fn get_HasCurrentHeader(&self, has_current: *mut BOOL) -> HRESULT;
    pub fn MoveNext(&self, has_next: *mut BOOL) -> HRESULT;
}

#[interface("30D68B7D-20D9-4752-A9CA-EC8448FBB5C1")]
pub unsafe trait ICoreWebView2NavigationCompletedEventArgs: IUnknown {
    pub fn get_IsSuccess(&self, is_success: *mut BOOL) -> HRESULT;
    pub fn get_WebErrorStatus(&self, web_error_status: *mut i32) -> HRESULT;
    pub fn get_NavigationId(&self, navigation_id: *mut u64) -> HRESULT;
}

#[interface("0F99A40C-E962-4207-9E92-E3D542EFF849")]
pub unsafe trait ICoreWebView2WebMessageReceivedEventArgs: IUnknown {
    pub fn get_Source(&self, value: *mut PWSTR) -> HRESULT;
    pub fn get_WebMessageAsJson(&self, value: *mut PWSTR) -> HRESULT;
    pub fn TryGetWebMessageAsString(&self, value: *mut PWSTR) -> HRESULT;
}

#[interface("34ACB11C-FC37-4418-9132-F9C21D1EAFB9")]
pub unsafe trait ICoreWebView2NewWindowRequestedEventArgs: IUnknown {
    pub fn get_Uri(&self, uri: *mut PWSTR) -> HRESULT;
    pub fn put_NewWindow(&self, new_window: *mut c_void) -> HRESULT;
    pub fn get_NewWindow(&self, new_window: *mut *mut c_void) -> HRESULT;
    pub fn put_Handled(&self, handled: BOOL) -> HRESULT;
    pub fn get_Handled(&self, handled: *mut BOOL) -> HRESULT;
    pub fn get_IsUserInitiated(&self, is_user_initiated: *mut BOOL) -> HRESULT;
    pub fn GetDeferral(&self, deferral: *mut *mut c_void) -> HRESULT;
    pub fn get_WindowFeatures(&self, value: *mut *mut c_void) -> HRESULT;
}

#[interface("453E667F-12C7-49D4-BE6D-DDBE7956F57A")]
pub unsafe trait ICoreWebView2WebResourceRequestedEventArgs: IUnknown {
    pub fn get_Request(&self, request: *mut *mut c_void) -> HRESULT;
    pub fn get_Response(&self, response: *mut *mut c_void) -> HRESULT;
    pub fn put_Response(&self, response: *mut c_void) -> HRESULT;
    pub fn GetDeferral(&self, deferral: *mut *mut c_void) -> HRESULT;
    pub fn get_ResourceContext(&self, context: *mut i32) -> HRESULT;
}

#[interface("97055CD4-512C-4264-8B5F-E3F446CEA6A5")]
pub unsafe trait ICoreWebView2WebResourceRequest: IUnknown {
    pub fn get_Uri(&self, uri: *mut PWSTR) -> HRESULT;
    pub fn put_Uri(&self, uri: PCWSTR) -> HRESULT;
    pub fn get_Method(&self, method: *mut PWSTR) -> HRESULT;
    pub fn put_Method(&self, method: PCWSTR) -> HRESULT;
    pub fn get_Content(&self, content: *mut *mut c_void) -> HRESULT;
    pub fn put_Content(&self, content: *mut c_void) -> HRESULT;
    pub fn get_Headers(&self, headers: *mut *mut c_void) -> HRESULT;
}

#[interface("4E8A3389-C9D8-4BD2-B6B5-124FEE6CC14D")]
pub unsafe trait ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler: IUnknown {
    pub fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT;
}

#[interface("6C4819F3-C9B7-4260-8127-C9F5BDE7F68C")]
pub unsafe trait ICoreWebView2CreateCoreWebView2ControllerCompletedHandler: IUnknown {
    pub fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT;
}

#[interface("02FAB84B-1428-4FB7-AD45-1B2E64736184")]
pub unsafe trait ICoreWebView2CreateCoreWebView2CompositionControllerCompletedHandler: IUnknown {
    pub fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT;
}

#[interface("9DA43CCC-26E1-4DAD-B56C-D8961C94C571")]
pub unsafe trait ICoreWebView2CursorChangedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("9ADBE429-F36D-432B-9DDC-F8881FBD76E3")]
pub unsafe trait ICoreWebView2NavigationStartingEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("364471E7-F2BE-4910-BDBA-D72077D51C4B")]
pub unsafe trait ICoreWebView2ContentLoadingEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("3C067F9F-5388-4772-8B48-79F7EF1AB37C")]
pub unsafe trait ICoreWebView2SourceChangedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("C79A420C-EFD9-4058-9295-3E8B4BCAB645")]
pub unsafe trait ICoreWebView2HistoryChangedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("D33A35BF-1C49-4F98-93AB-006E0533FE1C")]
pub unsafe trait ICoreWebView2NavigationCompletedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("57213F19-00E6-49FA-8E07-898EA01ECBD2")]
pub unsafe trait ICoreWebView2WebMessageReceivedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("D4C185FE-C81C-4989-97AF-2D3FA7AB5651")]
pub unsafe trait ICoreWebView2NewWindowRequestedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("F5F2B923-953E-4042-9F95-F3A118E1AFD4")]
pub unsafe trait ICoreWebView2DocumentTitleChangedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

#[interface("49511172-CC67-4BCA-9923-137112F4C4CC")]
pub unsafe trait ICoreWebView2ExecuteScriptCompletedHandler: IUnknown {
    pub fn Invoke(&self, error_code: HRESULT, result: PCWSTR) -> HRESULT;
}

#[interface("B99369F3-9B11-47B5-BC6F-8E7895FCEA17")]
pub unsafe trait ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler: IUnknown {
    pub fn Invoke(&self, error_code: HRESULT, result: PCWSTR) -> HRESULT;
}

#[interface("5A4F5069-5C15-47C3-8646-F4DE1C116670")]
pub unsafe trait ICoreWebView2GetCookiesCompletedHandler: IUnknown {
    pub fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT;
}

#[interface("AB00B74C-15F1-4646-80E8-E76341D25D71")]
pub unsafe trait ICoreWebView2WebResourceRequestedEventHandler: IUnknown {
    pub fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT;
}

// ---- The handlers the engine implements -----------------------------------------------------------------------------

// Each handler interface's object: a closure of its two arguments (a panic in it kept for the loop to resume: it
// can't unwind through WebView2's frames; E_FAIL told then). (Written out: `#[implement]` can't be used from a
// macro_rules! macro.)

#[::windows_core::implement(ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler)]
pub struct EnvironmentCompleted(Box<dyn Fn(HRESULT, *mut c_void) -> HRESULT>);

impl ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler_Impl for EnvironmentCompleted_Impl {
    unsafe fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || {
            (self.0)(error_code, result)
        })
    }
}

impl EnvironmentCompleted {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(HRESULT, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler {
        EnvironmentCompleted(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2CreateCoreWebView2ControllerCompletedHandler)]
pub struct ControllerCompleted(Box<dyn Fn(HRESULT, *mut c_void) -> HRESULT>);

impl ICoreWebView2CreateCoreWebView2ControllerCompletedHandler_Impl for ControllerCompleted_Impl {
    unsafe fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || {
            (self.0)(error_code, result)
        })
    }
}

impl ControllerCompleted {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(HRESULT, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2CreateCoreWebView2ControllerCompletedHandler {
        ControllerCompleted(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2CreateCoreWebView2CompositionControllerCompletedHandler)]
pub struct CompositionControllerCompleted(Box<dyn Fn(HRESULT, *mut c_void) -> HRESULT>);

impl ICoreWebView2CreateCoreWebView2CompositionControllerCompletedHandler_Impl for CompositionControllerCompleted_Impl {
    unsafe fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || {
            (self.0)(error_code, result)
        })
    }
}

impl CompositionControllerCompleted {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(HRESULT, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2CreateCoreWebView2CompositionControllerCompletedHandler {
        CompositionControllerCompleted(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2CursorChangedEventHandler)]
pub struct CursorChanged(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2CursorChangedEventHandler_Impl for CursorChanged_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl CursorChanged {
    /// The handler calling `f`.
    pub fn make(f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static) -> ICoreWebView2CursorChangedEventHandler {
        CursorChanged(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2NavigationStartingEventHandler)]
pub struct NavigationStarting(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2NavigationStartingEventHandler_Impl for NavigationStarting_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl NavigationStarting {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2NavigationStartingEventHandler {
        NavigationStarting(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2ContentLoadingEventHandler)]
pub struct ContentLoading(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2ContentLoadingEventHandler_Impl for ContentLoading_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl ContentLoading {
    /// The handler calling `f`.
    pub fn make(f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static) -> ICoreWebView2ContentLoadingEventHandler {
        ContentLoading(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2SourceChangedEventHandler)]
pub struct SourceChanged(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2SourceChangedEventHandler_Impl for SourceChanged_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl SourceChanged {
    /// The handler calling `f`.
    pub fn make(f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static) -> ICoreWebView2SourceChangedEventHandler {
        SourceChanged(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2HistoryChangedEventHandler)]
pub struct HistoryChanged(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2HistoryChangedEventHandler_Impl for HistoryChanged_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl HistoryChanged {
    /// The handler calling `f`.
    pub fn make(f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static) -> ICoreWebView2HistoryChangedEventHandler {
        HistoryChanged(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2NavigationCompletedEventHandler)]
pub struct NavigationCompleted(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2NavigationCompletedEventHandler_Impl for NavigationCompleted_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl NavigationCompleted {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2NavigationCompletedEventHandler {
        NavigationCompleted(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2WebMessageReceivedEventHandler)]
pub struct WebMessageReceived(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2WebMessageReceivedEventHandler_Impl for WebMessageReceived_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl WebMessageReceived {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2WebMessageReceivedEventHandler {
        WebMessageReceived(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2NewWindowRequestedEventHandler)]
pub struct NewWindowRequested(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2NewWindowRequestedEventHandler_Impl for NewWindowRequested_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl NewWindowRequested {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2NewWindowRequestedEventHandler {
        NewWindowRequested(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2DocumentTitleChangedEventHandler)]
pub struct DocumentTitleChanged(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2DocumentTitleChangedEventHandler_Impl for DocumentTitleChanged_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl DocumentTitleChanged {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2DocumentTitleChangedEventHandler {
        DocumentTitleChanged(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2WebResourceRequestedEventHandler)]
pub struct WebResourceRequested(Box<dyn Fn(*mut c_void, *mut c_void) -> HRESULT>);

impl ICoreWebView2WebResourceRequestedEventHandler_Impl for WebResourceRequested_Impl {
    unsafe fn Invoke(&self, sender: *mut c_void, args: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || (self.0)(sender, args))
    }
}

impl WebResourceRequested {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(*mut c_void, *mut c_void) -> HRESULT + 'static,
    ) -> ICoreWebView2WebResourceRequestedEventHandler {
        WebResourceRequested(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2ExecuteScriptCompletedHandler)]
pub struct ExecuteScriptCompleted(Box<dyn Fn(HRESULT, PCWSTR) -> HRESULT>);

impl ICoreWebView2ExecuteScriptCompletedHandler_Impl for ExecuteScriptCompleted_Impl {
    unsafe fn Invoke(&self, error_code: HRESULT, result: PCWSTR) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || {
            (self.0)(error_code, result)
        })
    }
}

impl ExecuteScriptCompleted {
    /// The handler calling `f`.
    pub fn make(f: impl Fn(HRESULT, PCWSTR) -> HRESULT + 'static) -> ICoreWebView2ExecuteScriptCompletedHandler {
        ExecuteScriptCompleted(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler)]
pub struct AddScriptCompleted(Box<dyn Fn(HRESULT, PCWSTR) -> HRESULT>);

impl ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler_Impl for AddScriptCompleted_Impl {
    unsafe fn Invoke(&self, error_code: HRESULT, result: PCWSTR) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || {
            (self.0)(error_code, result)
        })
    }
}

impl AddScriptCompleted {
    /// The handler calling `f`.
    pub fn make(
        f: impl Fn(HRESULT, PCWSTR) -> HRESULT + 'static,
    ) -> ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler {
        AddScriptCompleted(Box::new(f)).into()
    }
}

#[::windows_core::implement(ICoreWebView2GetCookiesCompletedHandler)]
pub struct GetCookiesCompleted(Box<dyn Fn(HRESULT, *mut c_void) -> HRESULT>);

impl ICoreWebView2GetCookiesCompletedHandler_Impl for GetCookiesCompleted_Impl {
    unsafe fn Invoke(&self, error_code: HRESULT, result: *mut c_void) -> HRESULT {
        kompoz_platform_sys::windows::sys::catch_panic(::windows::Win32::Foundation::E_FAIL, || {
            (self.0)(error_code, result)
        })
    }
}

impl GetCookiesCompleted {
    /// The handler calling `f`.
    pub fn make(f: impl Fn(HRESULT, *mut c_void) -> HRESULT + 'static) -> ICoreWebView2GetCookiesCompletedHandler {
        GetCookiesCompleted(Box::new(f)).into()
    }
}
