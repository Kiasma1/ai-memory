use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2_10,
    ICoreWebView2Controller,
};
use webview2_com::{
    BasicAuthenticationRequestedEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, SourceChangedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_core::{Interface, PCWSTR, PWSTR, w};

use crate::logic::{is_local_dashboard_url, is_safe_external_url, remembered_dashboard_url};
use crate::ops::{read_auth_token, shell_open, to_wide};

/// Lazy WebView2 session bound to the main window.
///
/// Created only when the window is opened and fully closed (`controller.Close()`)
/// when the window is closed to tray, so idle memory stays at ~5 MB. A monotonic
/// `generation` guard prevents an in-flight async creation callback from attaching
/// after the user has already closed the window.
#[derive(Clone)]
pub struct WebViewHost {
    user_data_dir: PathBuf,
    token_file: PathBuf,
    state: Rc<RefCell<InnerState>>,
}

struct InnerState {
    generation: u64,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    last_url: Option<String>,
}

impl WebViewHost {
    pub fn new(user_data_dir: PathBuf, token_file: PathBuf) -> Self {
        Self {
            user_data_dir,
            token_file,
            state: Rc::new(RefCell::new(InnerState {
                generation: 0,
                controller: None,
                webview: None,
                last_url: None,
            })),
        }
    }

    /// Open WebView2 inside `hwnd` if not yet created; if already active, keep the
    /// current page state untouched so re-focusing never discards scroll/search input.
    pub fn open(&self, hwnd: HWND) {
        let target_url = {
            let st = self.state.borrow();
            if st.webview.is_some() {
                return;
            }
            remembered_dashboard_url(st.last_url.as_deref())
        };

        let current_gen = {
            let mut st = self.state.borrow_mut();
            st.generation = st.generation.wrapping_add(1);
            st.generation
        };

        let _ = std::fs::create_dir_all(&self.user_data_dir);
        let udf_wide = to_wide(&self.user_data_dir.to_string_lossy());
        let state_env = self.state.clone();
        let token_file = self.token_file.clone();

        let env_handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |hr, env| {
                hr?;
                let Some(env) = env else {
                    return Ok(());
                };
                if state_env.borrow().generation != current_gen {
                    return Ok(());
                }
                let state_ctrl = state_env.clone();
                let token_file_ctrl = token_file.clone();
                let url_ctrl = target_url.clone();

                let ctrl_handler =
                    CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                        move |hr, controller| {
                            hr?;
                            let Some(controller) = controller else {
                                return Ok(());
                            };
                            if state_ctrl.borrow().generation != current_gen {
                                unsafe {
                                    let _ = controller.Close();
                                }
                                return Ok(());
                            }
                            attach_controller(
                                hwnd,
                                controller,
                                &state_ctrl,
                                token_file_ctrl.clone(),
                                &url_ctrl,
                            )?;
                            Ok(())
                        },
                    ));
                unsafe {
                    env.CreateCoreWebView2Controller(hwnd, &ctrl_handler)?;
                }
                Ok(())
            },
        ));

        unsafe {
            let _ = CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR(udf_wide.as_ptr()),
                None,
                &env_handler,
            );
        }
    }

    pub fn resize(&self, hwnd: HWND) {
        let st = self.state.borrow();
        if let Some(controller) = st.controller.as_ref() {
            let mut rect = RECT::default();
            unsafe {
                if GetClientRect(hwnd, &mut rect).is_ok() {
                    let _ = controller.SetBounds(rect);
                }
            }
        }
    }

    /// Tear down WebView2 completely while remembering the last visited local `/web/...` URL.
    pub fn close(&self) {
        let mut st = self.state.borrow_mut();
        st.generation = st.generation.wrapping_add(1);
        if let Some(wv) = st.webview.take() {
            unsafe {
                let mut src = PWSTR::null();
                if wv.Source(&mut src).is_ok() {
                    let current = take_pwstr(src);
                    if is_local_dashboard_url(&current) {
                        st.last_url = Some(current);
                    }
                }
            }
        }
        if let Some(controller) = st.controller.take() {
            unsafe {
                let _ = controller.Close();
            }
        }
    }
}

fn attach_controller(
    hwnd: HWND,
    controller: ICoreWebView2Controller,
    state: &Rc<RefCell<InnerState>>,
    token_file: PathBuf,
    target_url: &str,
) -> windows_core::Result<()> {
    unsafe {
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect).is_ok() {
            controller.SetBounds(rect)?;
        }
        controller.SetIsVisible(true)?;
        let webview = controller.CoreWebView2()?;

        // 1. In-memory Basic Auth strictly scoped to `http://127.0.0.1:49374`.
        // Guard against an infinite 401 retry loop (e.g., if the server switched
        // to human password auth) by auto-answering at most twice per window session.
        if let Ok(wv10) = webview.cast::<ICoreWebView2_10>() {
            let mut auth_token = 0i64;
            let token_path = token_file;
            let attempts = Rc::new(RefCell::new(0u32));
            let auth_handler = BasicAuthenticationRequestedEventHandler::create(Box::new(
                move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut uri_pwstr = PWSTR::null();
                    args.Uri(&mut uri_pwstr)?;
                    let uri = take_pwstr(uri_pwstr);
                    if !is_local_dashboard_url(&uri) {
                        args.SetCancel(true)?;
                        return Ok(());
                    }
                    let mut count = attempts.borrow_mut();
                    if *count >= 2 {
                        return Ok(());
                    }
                    if let Some(secret) = read_auth_token(&token_path) {
                        *count += 1;
                        let resp = args.Response()?;
                        let pass_wide = to_wide(&secret);
                        resp.SetUserName(w!("ai-memory"))?;
                        resp.SetPassword(PCWSTR(pass_wide.as_ptr()))?;
                    }
                    Ok(())
                },
            ));
            wv10.add_BasicAuthenticationRequested(&auth_handler, &mut auth_token)?;
        }

        // 2. Pin in-window navigation to `http://127.0.0.1:49374`; redirect external links.
        let mut nav_token = 0i64;
        let nav_handler =
            NavigationStartingEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut uri_pwstr = PWSTR::null();
                args.Uri(&mut uri_pwstr)?;
                let uri = take_pwstr(uri_pwstr);
                if !is_local_dashboard_url(&uri) {
                    args.SetCancel(true)?;
                    if is_safe_external_url(&uri) {
                        shell_open(&uri);
                    }
                }
                Ok(())
            }));
        webview.add_NavigationStarting(&nav_handler, &mut nav_token)?;

        // 3. Intercept `target="_blank"` / popup windows.
        let mut nw_token = 0i64;
        let nw_handler =
            NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut uri_pwstr = PWSTR::null();
                args.Uri(&mut uri_pwstr)?;
                let uri = take_pwstr(uri_pwstr);
                args.SetHandled(true)?;
                if is_local_dashboard_url(&uri) {
                    if let Some(wv) = sender {
                        let wide = to_wide(&uri);
                        let _ = wv.Navigate(PCWSTR(wide.as_ptr()));
                    }
                } else if is_safe_external_url(&uri) {
                    shell_open(&uri);
                }
                Ok(())
            }));
        webview.add_NewWindowRequested(&nw_handler, &mut nw_token)?;

        // 4. Remember the last local `/web/...` path across close/reopen cycles.
        let mut src_token = 0i64;
        let state_src = state.clone();
        let src_handler = SourceChangedEventHandler::create(Box::new(move |sender, _args| {
            if let Some(wv) = sender {
                let mut uri_pwstr = PWSTR::null();
                if wv.Source(&mut uri_pwstr).is_ok() {
                    let uri = take_pwstr(uri_pwstr);
                    if is_local_dashboard_url(&uri) {
                        state_src.borrow_mut().last_url = Some(uri);
                    }
                }
            }
            Ok(())
        }));
        webview.add_SourceChanged(&src_handler, &mut src_token)?;

        let wide_url = to_wide(target_url);
        webview.Navigate(PCWSTR(wide_url.as_ptr()))?;

        let mut st = state.borrow_mut();
        st.controller = Some(controller);
        st.webview = Some(webview);
    }
    Ok(())
}
