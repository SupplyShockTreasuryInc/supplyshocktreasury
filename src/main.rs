[... earlier output omitted: 2215 lines, 108590 characters dropped from the start ...]
                if !v.is_empty() {
                    d.set(k, v);
                }
            }
        });
    };

    // Page load: finish a Google/Apple return, or reopen a saved session.
    Effect::new(move |_| {
        let auth_return = take_auth_return();
        let saved = saved_token();
        spawn_local(async move {
            set_providers.set(api_providers().await);
        });
        match auth_return {
            Some((key, value)) if key == RETURN_ERROR_KEY => {
                set_step.set(3);
                set_mode.set(AuthMode::Create);
                ui.login_notice.set(provider_message(&value).to_string());
                ui.login_open.set(true);
                if !saved.is_empty() {
                    set_token.set(saved.clone());
                    load_account(saved, false);
                }
            }
            Some((_, code)) => {
                let bind = session_store().and_then(|s| s.get_item(BIND_KEY).ok().flatten()).unwrap_or_default();
                if let Some(s) = session_store() {
                    let _ = s.remove_item(BIND_KEY);
                }
                set_step.set(3);
                if bind.is_empty() {
                    set_mode.set(AuthMode::Create);
                    ui.login_notice.set("This sign-in was started in a different browser or tab. Please try signing in again.".into());
                    ui.login_open.set(true);
                    return;
                }
                set_returning.set(true);
                set_auth_msg.set("Finishing sign-in...".into());
                spawn_local(async move {
                    match api_auth_exchange(&code, &bind).await {
                        Ok(res) => {
                            save_token(&res.session.token);
                            restore_draft(&res.draft);
                            set_account_email.set(res.session.profile.email.clone());
                            let mut account = res.account;
                            // Answers from before the redirect fill anything the account does not have yet.
                            let p = &mut account.profile;
                            for k in ["title", "first_name", "middle_name", "last_name", "suffix", "street", "apt", "city", "state", "zip", "phone"] {
                                let v = jstr(&res.draft, k);
                                if p.details.get(k).is_empty() && !v.is_empty() {
                                    p.details.set(k, v);
                                }
                            }
                            if p.categories.is_empty() {
                                let c = chosen_categories();
                                if !c.is_empty() {
                                    p.categories = c;
                                }
                            }
                            apply_account(account, true);
                            set_token.set(res.session.token);
                            set_auth_msg.set(String::new());
                        }
                        Err(e) => {
                            set_mode.set(AuthMode::Create);
                            ui.login_notice.set(match (e.status, e.code.as_str()) {
                                (0, "unreachable") => "Could not reach the intake service to finish signing in. You are not signed in. Please try again.".to_string(),
                                (_, "invalid_code") if !e.message.is_empty() => e.message,
                                _ if !e.message.is_empty() && e.status < 500 => e.message,
                                _ => "Sign-in did not complete. You are not signed in. Please try again.".to_string(),
                            });
                            ui.login_open.set(true);
                        }
                    }
                    set_returning.set(false);
                });
            }
            _ => {
                if !saved.is_empty() {
                    set_token.set(saved.clone());
                    set_step.set(3);
                    load_account(saved, false);
                }
            }
        }
    });

    let next_from_1 = move |_| {
        let n = name.get_untracked().trim().to_string();
        let e = email.get_untracked().trim().to_string();
        let s = state.get_untracked().trim().to_string();
        set_name_err.set(if n.is_empty() { "Enter your legal name.".into() } else { String::new() });
        set_email_err.set(if e.is_empty() {
            "Enter your email.".into()
        } else if !valid_email(&e) {
            "Enter a valid email address.".into()
        } else {
            String::new()
        });
        set_state_err.set(if s.is_empty() { "Enter your state of residence.".into() } else { String::new() });
        if n.is_empty() {
            focus_id("p-name");
        } else if e.is_empty() || !valid_email(&e) {
            focus_id("p-email");
        } else if s.is_empty() {
            focus_id("p-state");
        } else {
            set_step.set(2);
        }
    };

    // Prefills step 3 from step 1. Anything already typed in step 3 is kept (step 3 values win).
    let prefill_step3 = move || {
        if acct_email.get_untracked().trim().is_empty() {
            set_acct_email.set(email.get_untracked().trim().to_string());
        }
        let (first, middle, last, suffix) = split_legal_name(&name.get_untracked());
        let s1 = state.get_untracked().trim().to_string();
        let first_time = !prefilled.get_untracked();
        set_details.update(|d| {
            let fill = |d: &mut Details, k: &str, v: String| {
                if d.get(k).trim().is_empty() && !v.is_empty() {
                    d.set(k, v);
                }
            };
            if first_time || (d.first_name.trim().is_empty() && d.last_name.trim().is_empty()) {
                fill(d, "first_name", first);
                fill(d, "middle_name", middle);
                fill(d, "last_name", last);
                fill(d, "suffix", suffix);
            }
            fill(d, "state", s1);
        });
        set_prefilled.set(true);
    };

    let next_from_2 = move |_| {
        if qualifies() {
            set_cats_err.set(String::new());
            prefill_step3();
            set_mode.set(AuthMode::Create);
            set_auth_msg.set(String::new());
            set_step.set(3);
        } else {
            set_cats_err.set("Check a category to continue. If none applies, this offering is not open to you.".into());
        }
    };

    let do_auth = move |_| {
        if !ELIGIBILITY_OPEN || form_busy.get_untracked() {
            return;
        }
        let m = mode.get_untracked();
        let e = acct_email.get_untracked().trim().to_string();
        let pw = password.get_untracked();
        set_acct_email_err.set(if e.is_empty() {
            "Enter your email.".into()
        } else if !valid_email(&e) {
            "Enter a valid email address.".into()
        } else {
            String::new()
        });
        set_pw_err.set(if pw.is_empty() {
            "Enter your password.".into()
        } else if m == AuthMode::Create && pw.chars().count() < MIN_PASSWORD_LEN {
            format!("Use a password with at least {MIN_PASSWORD_LEN} characters.")
        } else {
            String::new()
        });
        let pw2 = password2.get_untracked();
        set_pw2_err.set(if m == AuthMode::Create && (pw2.is_empty() || pw2 != pw) {
            "Passwords do not match.".into()
        } else {
            String::new()
        });
        let d = details.get_untracked();
        let errs = if m == AuthMode::Create { validate_details(&d, true) } else { Vec::new() };
        set_detail_errs.set(errs.clone());
        if m == AuthMode::Create {
            if let Some((k, _)) = errs.first() {
                set_auth_msg.set("Please fix the fields marked above.".into());
                focus_id(&format!("p-{}", k.replace('_', "-")));
                return;
            }
        }
        if !acct_email_err.get_untracked().is_empty() {
            focus_id("p-acct-email");
            return;
        }
        if !pw_err.get_untracked().is_empty() {
            focus_id("p-password");
            return;
        }
        if !pw2_err.get_untracked().is_empty() {
            focus_id("p-password2");
            return;
        }
        set_auth_busy.set(true);
        set_auth_msg.set(if m == AuthMode::Create { "Creating your account...".into() } else { "Signing in...".into() });
        spawn_local(async move {
            let result = if m == AuthMode::Create {
                api_register(&e, &pw, &d, &chosen_categories()).await
            } else {
                api_login(&e, &pw).await
            };
            set_password.set(String::new());
            set_password2.set(String::new());
            match result {
                Ok(session) => {
                    save_token(&session.token);
                    set_account_email.set(if session.profile.email.is_empty() { e.clone() } else { session.profile.email.clone() });
                    set_token.set(session.token.clone());
                    set_auth_msg.set(String::new());
                    set_needs_details.set(!session.profile.profile_complete);
                    load_account(session.token, m == AuthMode::Create);
                    if m == AuthMode::Create {
                        // Show what was just entered until the saved profile loads.
                        set_adetails.set(d.clone());
                    }
                }
                Err(err) => {
                    if m == AuthMode::Create && !err.fields.is_empty() {
                        set_detail_errs.set(err.fields.clone());
                    }
                    let msg = match (m, err.status, err.code.as_str()) {
                        (_, 0, "unreachable") => UNREACHABLE.to_string(),
                        (_, _, "bad_reply") => BAD_REPLY.to_string(),
                        (AuthMode::Create, 400, "invalid_fields") => "Please fix the fields marked above.".to_string(),
                        // The worker says "Sign in instead."; point to the header Sign In instead.
                        (AuthMode::Create, 409, "account_exists") => "An account already exists for this email. Use Sign In at the top of the page.".to_string(),
                        (AuthMode::Create, 409, _) if !err.message.is_empty() => err.message.clone(),
                        (AuthMode::Create, 409, _) => "An account already exists for this email. Use Sign In at the top of the page.".to_string(),
                        (AuthMode::SignIn, 401, _) | (AuthMode::SignIn, 400, _) | (AuthMode::SignIn, 404, _) => {
                            if err.code == "provider_only" && !err.message.is_empty() { err.message.clone() } else { "The email or password is incorrect.".to_string() }
                        }
                        (_, 429, _) => "Too many attempts. Please wait 15 minutes and try again.".to_string(),
                        _ if !err.message.is_empty() && err.status < 500 => err.message.clone(),
                        _ => "The intake service could not complete this request. Nothing was changed. Please try again later.".to_string(),
                    };
                    set_auth_msg.set(msg);
                }
            }
            set_auth_busy.set(false);
        });
    };

    // Starts Google or Apple sign-in. The step 1-3 answers are kept on the server, not in the URL.
    let start_provider = move |provider: &'static str| {
        if form_busy.get_untracked() {
            return;
        }
        set_provider_busy.set(provider.to_string());
        set_auth_msg.set(if provider == "google" { "Opening Google...".into() } else { "Opening Apple...".into() });
        spawn_local(async move {
            let bind = random_hex();
            let Some(bind_hash) = sha256_hex(&bind).await else {
                set_auth_msg.set("This browser cannot start that sign-in. Please use an email and password.".into());
                set_provider_busy.set(String::new());
                return;
            };
            let mut draft = details.get_untracked().to_json();
            draft["legal_name"] = serde_json::json!(name.get_untracked().trim());
            draft["email"] = serde_json::json!(if email.get_untracked().trim().is_empty() { acct_email.get_untracked().trim().to_string() } else { email.get_untracked().trim().to_string() });
            let c = cats.get_untracked();
            draft["categories"] = serde_json::json!(CATEGORIES.iter().zip(c.iter()).filter(|(_, on)| **on).map(|(cat, _)| cat.1).collect::<Vec<_>>());
            if let Some(s) = session_store() {
                let _ = s.set_item(BIND_KEY, &bind);
            }
            match api_auth_start(provider, &bind_hash, draft).await {
                Ok(url) => {
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&url);
                    }
                }
                Err(e) => {
                    set_auth_msg.set(match (e.status, e.code.as_str()) {
                        (0, "unreachable") => UNREACHABLE.to_string(),
                        _ if !e.message.is_empty() && e.status < 500 => e.message,
                        _ => "That sign-in option is not available right now. Please use an email and password.".to_string(),
                    });
                    set_provider_busy.set(String::new());
                }
            }
        });
    };

    let on_files_chosen = move |ev: web_sys::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&ev);
        let chosen = files_from_input(&input);
        input.set_value("");
        let t = token.get_untracked();
        if chosen.is_empty() || t.is_empty() || uploading.get_untracked() {
            return;
        }
        set_uploading.set(true);
        set_file_msg.set(String::new());
        set_upload_results.set(Vec::new());
        spawn_local(async move {
            let mut results = Vec::new();
            let mut uploaded_any = false;
            let mut session_ended = false;
            for file in chosen {
                let fname = file.name();
                let problem = if !has_allowed_extension(&fname) || !file_signature_ok(&file).await {
                    Some("Not uploaded. Only PDF, JPG, and PNG files are accepted.".to_string())
                } else if file.size() > MAX_UPLOAD_BYTES {
                    Some(format!("Not uploaded. This file is too large ({}). Each file must be 10 MB or smaller.", format_size(file.size())))
                } else if file.size() <= 0.0 {
                    Some("Not uploaded. This file is empty.".to_string())
                } else {
                    None
                };
                if let Some(message) = problem {
                    results.push(UploadResult { name: fname, ok: false, message });
                    continue;
                }
                match api_upload(&t, &file).await {
                    Ok(()) => {
                        uploaded_any = true;
                        results.push(UploadResult { name: fname, ok: true, message: "Uploaded.".into() });
                    }
                    Err(e) if e.is_auth() => {
                        session_ended = true;
                        break;
                    }
                    Err(e) => {
                        let message = match (e.status, e.code.as_str()) {
                            (0, "unreachable") => "Not uploaded. Could not reach the intake service.".to_string(),
                            (_, "bad_reply") => "Not confirmed. The intake service sent an unexpected reply.".to_string(),
                            (413, _) => "Not uploaded. This file is too large.".to_string(),
                            (415, _) => "Not uploaded. Only PDF, JPG, and PNG files are accepted.".to_string(),
                            // The worker's own message already says the file was not uploaded: show it once.
                            (_, _) if e.message.starts_with("This file was not uploaded") => e.message.clone(),
                            (_, _) if !e.message.is_empty() => format!("Not uploaded. {}", e.message),
                            _ => format!("Not uploaded. The intake service refused the upload (HTTP {}).", e.status),
                        };
                        results.push(UploadResult { name: fname, ok: false, message });
                    }
                }
            }
            if session_ended {
                set_uploading.set(false);
                end_session(EXPIRED.to_string());
                return;
            }
            let failed = results.iter().filter(|r| !r.ok).count();
            let ok = results.len() - failed;
            set_file_msg.set(match (ok, failed) {
                (0, f) => format!("No files were uploaded. {f} could not be uploaded."),
                (o, 0) => format!("{o} file(s) uploaded."),
                (o, f) => format!("{o} file(s) uploaded. {f} could not be uploaded."),
            });
            set_upload_results.set(results);
            set_uploading.set(false);
            if uploaded_any {
                set_submit_msg.set(String::new());
                load_account(t, true);
            }
        });
    };

    let open_file = move |id: String, fname: String| {
        let t = token.get_untracked();
        if t.is_empty() || id.is_empty() || !opening.get_untracked().is_empty() {
            return;
        }
        set_opening.set(id.clone());
        set_file_msg.set(String::new());
        spawn_local(async move {
            match api_download(&t, &id).await {
                Ok(blob) => open_blob(&blob, &fname),
                Err(e) if e.is_auth() => end_session(EXPIRED.to_string()),
                Err(e) if e.status == 404 => set_file_msg.set("That file could not be opened. It may have been removed.".into()),
                Err(e) => set_file_msg.set(if e.message.is_empty() { "That file could not be opened. Please try again.".into() } else { e.message }),
            }
            set_opening.set(String::new());
        });
    };

    // Saves details, wallet and categories without submitting. "finishing" is the finish-your-details screen.
    let save_details = move |finishing: bool| {
        let t = token.get_untracked();
        if t.is_empty() || busy() || loading.get_untracked() {
            return;
        }
        let d = adetails.get_untracked();
        let w = wallet.get_untracked().trim().to_string();
        let mut errs = validate_details(&d, true);
        set_wallet_err.set(if finishing && w.is_empty() {
            String::new()
        } else if w.is_empty() || looks_like_xrpl_address(&w) {
            String::new()
        } else {
            "Enter the XRP Ledger r-address you control.".into()
        });
        if finishing {
            set_cats_err.set(if qualifies() { String::new() } else { "Check at least one category.".into() });
            if !qualifies() && errs.is_empty() {
                errs.push(("categories".into(), String::new()));
            }
        }
        set_adetail_errs.set(errs.clone());
        if !errs.is_empty() || !wallet_err.get_untracked().is_empty() {
            set_save_msg.set("Please fix the fields marked above. Nothing was saved.".into());
            if let Some((k, _)) = errs.iter().find(|(k, _)| k != "categories") {
                focus_id(&format!("a-{}", k.replace('_', "-")));
            }
            return;
        }
        set_saving.set(true);
        set_save_msg.set("Saving...".into());
        spawn_local(async move {
            match api_save_profile(&t, &d, &w, &chosen_categories()).await {
                Ok(data) => {
                    let complete = data.profile.profile_complete;
                    apply_account(data, true);
                    if finishing && !complete {
                        set_needs_details.set(true);
                        set_save_msg.set("Saved, but some required details are still missing. Please check the fields above.".into());
                    } else {
                        set_save_msg.set("Your details are saved.".into());
                        if finishing {
                            set_submit_msg.set(String::new());
                        }
                    }
                }
                Err(e) if e.is_auth() => end_session(EXPIRED.to_string()),
                Err(e) => {
                    if !e.fields.is_empty() {
                        set_adetail_errs.set(e.fields.clone());
                    }
                    set_save_msg.set(match (e.status, e.code.as_str()) {
                        (0, "unreachable") => "Could not reach the intake service. Your details were not saved.".to_string(),
                        (_, "bad_reply") => "The intake service did not confirm that your details were saved. Please try again.".to_string(),
                        _ if !e.message.is_empty() => format!("Not saved. {}", e.message),
                        _ => format!("Not saved. The intake service refused the change (HTTP {}).", e.status),
                    });
                }
            }
            set_saving.set(false);
        });
    };

    let submit_review = move |_| {
        let t = token.get_untracked();
        if t.is_empty() || busy() || loading.get_untracked() {
            return;
        }
        let d = adetails.get_untracked();
        let w = wallet.get_untracked().trim().to_string();
        let errs = validate_details(&d, true);
        set_wallet_err.set(if looks_like_xrpl_address(&w) { String::new() } else { "Enter the XRP Ledger r-address you control.".into() });
        set_cats_err.set(if qualifies() { String::new() } else { "Check at least one category.".into() });
        set_adetail_errs.set(errs.clone());
        if !errs.is_empty() || !looks_like_xrpl_address(&w) || !qualifies() {
            set_submit_msg.set("Please fix the fields marked above before submitting.".into());
            return;
        }
        if files.get_untracked().is_empty() {
            set_submit_msg.set("Upload at least one proof document before you submit for review.".into());
            return;
        }
        let cats_str = chosen_categories();
        set_submitting.set(true);
        set_submit_msg.set("Submitting...".into());
        spawn_local(async move {
            match api_submit(&t, &d, &w, &cats_str).await {
                Ok((data, already)) => {
                    apply_account(data, true);
                    set_submit_msg.set(if already { "Your packet is already submitted for review. Nothing new has changed since then.".into() } else { String::new() });
                    set_save_msg.set(String::new());
                    load_account(t, true);
                }
                Err(e) if e.is_auth() => end_session(EXPIRED.to_string()),
                Err(e) if e.status == 409 && e.code == "submit_in_progress" => {
                    // Another click is still being processed. Check the account and show its real state, calmly.
                    match api_files(&t).await {
                        Ok(data) => {
                            let done = data.profile.status == "submitted" && !data.has_unsubmitted_changes;
                            apply_account(data, true);
                            set_submit_msg.set(if done { "Your packet is submitted for review.".into() } else { "Your submission is still being processed. Please wait a moment, then check this page again.".into() });
                        }
                        Err(e2) if e2.is_auth() => end_session(EXPIRED.to_string()),
                        Err(_) => set_submit_msg.set("Your submission is still being processed. Please wait a moment, then check this page again.".into()),
                    }
                }
                Err(e) => {
                    if !e.fields.is_empty() {
                        set_adetail_errs.set(e.fields.clone());
                    }
                    set_submit_msg.set(match (e.status, e.code.as_str()) {
                        (0, "unreachable") => "Could not reach the intake service. Your package was not submitted for review.".to_string(),
                        (_, "bad_reply") => "The intake service did not confirm the submission. Please try again later.".to_string(),
                        _ if !e.message.is_empty() => format!("Not submitted. {}", e.message),
                        _ => format!("Not submitted. The intake service refused the submission (HTTP {}).", e.status),
                    })
                }
            }
            set_submitting.set(false);
        });
    };

    Effect::new(move |_| {
        ui.signed_in.set(signed_in());
    });

    // Header "Sign Out".
    Effect::new(move |prev: Option<u32>| {
        let n = ui.signout_request.get();
        if prev.is_some() && prev != Some(n) {
            end_session("You are signed out.".into());
        }
        n
    });

    // Header sign-in panel signed in: open that account here.
    Effect::new(move |prev: Option<u32>| {
        let n = ui.login_done.get();
        if prev.is_some() && prev != Some(n) {
            let saved = saved_token();
            if !saved.is_empty() {
                set_auth_msg.set(String::new());
                set_step.set(3);
                set_token.set(saved.clone());
                load_account(saved, false);
                set_timeout(scroll_to_intake, std::time::Duration::from_millis(80));
            }
        }
        n
    });

    // Header "My Account".
    Effect::new(move |prev: Option<u32>| {
        let n = ui.account_request.get();
        if prev.is_some() && prev != Some(n) {
            set_timeout(scroll_to_intake, std::time::Duration::from_millis(80));
        }
        n
    });

    // "Need an account? Start the intake".
    Effect::new(move |prev: Option<u32>| {
        let n = ui.intake_request.get();
        if prev.is_some() && prev != Some(n) && token.get_untracked().is_empty() {
            set_step.set(1);
            set_timeout(|| { scroll_to_intake(); focus_id("p-name"); }, std::time::Duration::from_millis(80));
        }
        n
    });

    let step_class = move |n: u8| step.get() == n || (n == 3 && signed_in());
    let submit_done = move || submitted.get() && !has_unsubmitted.get();

    let provider_buttons = move || view! {
        <Show when=any_provider>
            <div class="provider-block">
                <div class="or-divider" role="separator"><span>"or"</span></div>
                <div class="provider-buttons">
                    <Show when=move || providers.get().0>
                        <button class="provider-btn google-btn" type="button" disabled=move || form_busy.get() on:click=move |_| start_provider("google")>
                            <span class="g-logo" aria-hidden="true">
                                <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" width="20" height="20">
                                    <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"/>
                                    <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"/>
                                    <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"/>
                                    <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"/>
                                </svg>
                            </span>
                            <span>{move || if provider_busy.get() == "google" { "Opening Google..." } else { "Continue with Google" }}</span>
                        </button>
                    </Show>
                    <Show when=move || providers.get().1>
                        <button class="provider-btn apple-btn" type="button" disabled=move || form_busy.get() on:click=move |_| start_provider("apple")>
                            <span class="apple-logo" aria-hidden="true">
                                <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="20" height="20" fill="currentColor">
                                    <path d="M16.37 12.63c-.03-2.6 2.12-3.85 2.22-3.91-1.21-1.77-3.09-2.01-3.76-2.04-1.6-.16-3.12.94-3.93.94-.81 0-2.06-.92-3.39-.89-1.74.03-3.35 1.01-4.25 2.57-1.81 3.14-.46 7.79 1.3 10.34.86 1.25 1.89 2.65 3.24 2.6 1.3-.05 1.79-.84 3.36-.84 1.57 0 2.01.84 3.39.81 1.4-.02 2.29-1.27 3.14-2.53.99-1.45 1.4-2.85 1.42-2.92-.03-.01-2.72-1.04-2.74-4.13zM13.8 5.03c.72-.87 1.2-2.08 1.07-3.28-1.03.04-2.28.69-3.02 1.55-.66.77-1.24 2-1.09 3.18 1.15.09 2.32-.58 3.04-1.45z"/>
                                </svg>
                            </span>
                            <span>{move || if provider_busy.get() == "apple" { "Opening Apple..." } else { "Continue with Apple" }}</span>
                        </button>
                    </Show>
                </div>
            </div>
        </Show>
    };

    view! {
        <section class="card elig intake" class:locked=!ELIGIBILITY_OPEN>
            <div class="elig-lock" aria-hidden=ELIGIBILITY_OPEN.to_string()>
                <h2>"Eligibility"</h2>
                <div class="badge">"Sale date to be determined."</div>
                <p class="doc-change-notice" role="note">"Sale date has not been determined. The site will be updated at least 24 hours before the sale date. Submit the form if you want an email when the date is set."</p>
            </div>

            <div class="elig-body" inert=(!ELIGIBILITY_OPEN).then_some("") aria-hidden=(!ELIGIBILITY_OPEN).to_string()>
            <Show when=move || ELIGIBILITY_OPEN>
                <h2>"Eligibility"</h2>
                <div class="badge">"Sale date to be determined."</div>
                <p class="doc-change-notice" role="note">"Sale date has not been determined. The site will be updated at least 24 hours before the sale date. Submit the form if you want an email when the date is set."</p>
            </Show>
            <ol class="steps" aria-label="Eligibility steps">
                <li class="step" class:on=move || step_class(1) aria-current=move || (step.get()==1 && !signed_in()).then_some("step")>"1  Identify"</li>
                <li class="step" class:on=move || step_class(2) aria-current=move || (step.get()==2 && !signed_in()).then_some("step")>"2  Qualify"</li>
                <li class="step" class:on=move || step_class(3) aria-current=move || (step.get()==3 || signed_in()).then_some("step")>"3  Create Account"</li>
            </ol>
            <p>"Step 3 is where you create an account or sign in. Then you upload your proof documents and submit them for review. This does not verify you, and it does not buy SST."</p>

            <Show when=move || step.get()==1 && !signed_in()>
                <form novalidate on:submit=move |ev| { ev.prevent_default(); next_from_1(()); }>
                <div class="form-grid">
                    <div>
                        <label for="p-name">"Legal name"</label>
                        <input id="p-name" type="text" autocomplete="name" prop:value=move || name.get() on:input=move |ev| { set_name.set(event_target_value(&ev)); set_name_err.set(String::new()); } aria-invalid=move || (!name_err.get().is_empty()).to_string() aria-describedby="p-name-err" />
                        <p class="field-error" id="p-name-err">{move || name_err.get()}</p>
                    </div>
                    <div>
                        <label for="p-email">"Email"</label>
                        <input id="p-email" type="email" autocomplete="email" prop:value=move || email.get() on:input=move |ev| { set_email.set(event_target_value(&ev)); set_email_err.set(String::new()); } aria-invalid=move || (!email_err.get().is_empty()).to_string() aria-describedby="p-email-err" />
                        <p class="field-error" id="p-email-err">{move || email_err.get()}</p>
                    </div>
                    <div>
                        <label for="p-state">"State of residence"</label>
                        <input id="p-state" type="text" autocomplete="address-level1" prop:value=move || state.get() on:input=move |ev| { set_state.set(event_target_value(&ev)); set_state_err.set(String::new()); } aria-invalid=move || (!state_err.get().is_empty()).to_string() aria-describedby="p-state-err" />
                        <p class="field-error" id="p-state-err">{move || state_err.get()}</p>
                    </div>
                </div>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="submit">"Continue"</button>
                </div>
                </form>
                <p class="note signin-link">"Already have an account? " <button class="linkbtn" type="button" on:click=move |_| { ui.login_notice.set(String::new()); ui.login_open.set(true); }>"Sign In at the top of the page"</button></p>
            </Show>

            <Show when=move || step.get()==2 && !signed_in()>
                <form novalidate on:submit=move |ev| { ev.prevent_default(); next_from_2(()); }>
                <p>"Check every category that applies. One is enough to continue. None of these is proof."</p>
                <fieldset class="cats" aria-describedby="p-cats-err">
                    <legend class="sr-only">"Accredited investor categories"</legend>
                    {CATEGORIES.iter().enumerate().map(|(i, cat)| {
                        let text = cat.2;
                        view! {
                            <label class="check"><input type="checkbox" prop:checked=move || cats.get()[i] on:change=move |ev| { let on = event_target_checked(&ev); set_cats.update(|c| c[i] = on); set_cats_err.set(String::new()); } />{text}</label>
                        }
                    }).collect_view()}
                </fieldset>
                <p class="field-error" id="p-cats-err" role="alert">{move || cats_err.get()}</p>
                <div class="row">
                    <button class="btn" type="button" on:click=move |_| set_step.set(1)>"Back"</button>
                    <button class="btn" type="submit">"See if I can continue"</button>
                </div>
                <Show when=move || !qualifies() && cats_err.get().is_empty()>
                    <p class="note">"Check a category to continue. If none applies, this offering is not open to you."</p>
                </Show>
                </form>
            </Show>

            <Show when=move || returning.get() && !signed_in()>
                <p class="toast" role="status" aria-live="polite">"Finishing sign-in..."</p>
            </Show>

            <Show when=move || step.get()==3 && !signed_in() && !returning.get()>
                <Show when=move || mode.get()==AuthMode::Create>
                    <p>"Enter your basic information and choose a password. After that you can upload proof documents over more than one visit and submit them for review when you are ready."</p>
                </Show>
                <form class="auth-form" novalidate on:submit=move |ev| { ev.prevent_default(); do_auth(()); }>
                <Show when=move || mode.get()==AuthMode::Create>
                    <DetailsFields prefix="p-" details set_details errors=detail_errs set_errors=set_detail_errs disabled=form_busy />
                </Show>
                <div class="form-grid auth-stack">
                    <div class="field">
                        <label for="p-acct-email">"Email"</label>
                        <input id="p-acct-email" type="email" autocomplete="email" prop:value=move || acct_email.get() on:input=move |ev| { set_acct_email.set(event_target_value(&ev)); set_acct_email_err.set(String::new()); } aria-invalid=move || (!acct_email_err.get().is_empty()).to_string() aria-describedby="p-acct-email-err" />
                        <p class="field-error" id="p-acct-email-err">{move || acct_email_err.get()}</p>
                    </div>
                    <div class="field">
                        <label for="p-password">"Password (you choose, 8+ characters)"</label>
                        <input id="p-password" type="password" autocomplete="new-password" prop:value=move || password.get() on:input=move |ev| { set_password.set(event_target_value(&ev)); set_pw_err.set(String::new()); if password2.get_untracked() == password.get_untracked() { set_pw2_err.set(String::new()); } } aria-invalid=move || (!pw_err.get().is_empty()).to_string() aria-describedby="p-password-err" />
                        <p class="field-error" id="p-password-err">{move || pw_err.get()}</p>
                    </div>
                    <Show when=move || mode.get()==AuthMode::Create>
                        <div class="field">
                            <label for="p-password2">"Re-enter password"</label>
                            <input id="p-password2" type="password" autocomplete="new-password" prop:value=move || password2.get() on:input=move |ev| { set_password2.set(event_target_value(&ev)); if password2.get_untracked() == password.get_untracked() { set_pw2_err.set(String::new()); } } aria-invalid=move || (!pw2_err.get().is_empty()).to_string() aria-describedby="p-password2-err" />
                            <p class="field-error" id="p-password2-err">{move || pw2_err.get()}</p>
                        </div>
                    </Show>
                </div>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="button" disabled=move || form_busy.get() on:click=move |_| set_step.set(2)>"Back"</button>
                    <button class="btn" type="submit" disabled=move || form_busy.get()>
                        {move || if auth_busy.get() { "Please wait..." } else { "Create account" }}
                    </button>
                </div>
                </form>
                {provider_buttons()}
                <p class="toast" role="status" aria-live="polite">{move || auth_msg.get()}</p>
            </Show>

            <Show when=show_details>
                <div class="account finish-details">
                <div class="row account-head">
                    <p class="account-who">"Signed in as " <b>{move || account_email.get()}</b></p>
                </div>
                <h3 class="account-sub">"Finish your details"</h3>
                <p>"Before you upload documents, please complete your basic information. Required fields must be filled in. After this you can upload proof documents and submit them for review."</p>
                <form novalidate on:submit=move |ev| { ev.prevent_default(); save_details(true); }>
                <DetailsFields prefix="a-" details=adetails set_details=set_adetails errors=adetail_errs set_errors=set_adetail_errs disabled=acct_form_busy />
                <Show when=move || !qualifies()>
                    <fieldset class="cats" aria-describedby="a-cats-err">
                        <legend>"How you qualify"</legend>
                        {CATEGORIES.iter().enumerate().map(|(i, cat)| {
                            let text = cat.2;
                            view! {
                                <label class="check"><input type="checkbox" prop:checked=move || cats.get()[i] on:change=move |ev| { let on = event_target_checked(&ev); set_cats.update(|c| c[i] = on); set_cats_err.set(String::new()); } />{text}</label>
                            }
                        }).collect_view()}
                    </fieldset>
                    <p class="field-error" id="a-cats-err" role="alert">{move || cats_err.get()}</p>
                </Show>
                <label for="a-wallet">"XRP Ledger wallet you control (r-address). Not an exchange. Not a DEX."</label>
                <input id="a-wallet" type="text" autocomplete="off" spellcheck="false" placeholder="r... on the XRP Ledger" prop:value=move || wallet.get() on:input=move |ev| { set_wallet.set(event_target_value(&ev)); set_wallet_err.set(String::new()); } disabled=move || acct_form_busy.get() aria-invalid=move || (!wallet_err.get().is_empty()).to_string() aria-describedby="a-wallet-hint a-wallet-err" />
                <p class="note" id="a-wallet-hint">"Optional for now. You can add it later from your account, but it is needed before you submit for review."</p>
                <p class="field-error" id="a-wallet-err">{move || wallet_err.get()}</p>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="submit" disabled=move || busy()>{move || if saving.get() { "Saving..." } else { "Save and continue" }}</button>
                </div>
                </form>
                <p class="toast" role="status" aria-live="polite">{move || save_msg.get()}</p>
                </div>
            </Show>

            <Show when=show_account>
                <div class="account">
                <div class="row account-head">
                    <p class="account-who">"Signed in as " <b>{move || account_email.get()}</b></p>
                </div>

                <Show when=move || submitted.get()>
                    <div class="result submitted" role="status">
                        <b>"Submitted for review"</b>
                        {move || { let d = format_date(&submitted_at.get()); if d.is_empty() { ".".to_string() } else { format!(" on {d}.") } }}
                        {move || if submission_count.get() > 1 {
                            let d = format_date(&last_submitted_at.get());
                            if d.is_empty() { String::new() } else { format!(" Last submitted on {d}.") }
                        } else { String::new() }}
                        " The Company reviews the documents. Submitting does not verify you, authorize a wallet, or accept a subscription. You can still upload more documents and submit again."
                    </div>
                </Show>
                <Show when=move || submitted.get() && has_unsubmitted.get()>
                    <div class="result unsubmitted-notice" role="status">
                        {move || {
                            let mut parts = Vec::new();
                            let n = unsubmitted_files.get();
                            if n == 1 { parts.push("1 newly added file has".to_string()); }
                            else if n > 1 { parts.push(format!("{n} newly added files have")); }
                            if details_changed.get() { parts.push(if parts.is_empty() { "Your saved details have".to_string() } else { "and your saved details have".to_string() }); }
                            format!("{} not been submitted yet. Click Submit for Review to send {} to the Company.", parts.join(" "), if n > 0 { "them" } else { "the change" })
                        }}
                    </div>
                </Show>
                <Show when=move || !submitted.get()>
                    <div class="result">"You may meet a Rule 501(a) category. That is not verification. Attach the matching proof below. The memorandum is still not available from this page."</div>
                </Show>
                <p>"Send IRS forms, statements dated within three months, license proof, entity evidence, or a third-party letter. Do not put a Social Security number in the form."</p>

                <h3 class="account-sub">"Your details"</h3>
                <DetailsFields prefix="a-" details=adetails set_details=set_adetails errors=adetail_errs set_errors=set_adetail_errs disabled=acct_form_busy />
                <label for="p-wallet">"XRP Ledger wallet you control (r-address). Not an exchange. Not a DEX."</label>
                <input id="p-wallet" type="text" autocomplete="off" spellcheck="false" placeholder="r... on the XRP Ledger" prop:value=move || wallet.get() on:input=move |ev| { set_wallet.set(event_target_value(&ev)); set_wallet_err.set(String::new()); } aria-invalid=move || (!wallet_err.get().is_empty()).to_string() aria-describedby="p-wallet-err" />
                <p class="field-error" id="p-wallet-err">{move || wallet_err.get()}</p>
                <fieldset class="cats" aria-describedby="a-cats-err">
                    <legend>"How you qualify"</legend>
                    {CATEGORIES.iter().enumerate().map(|(i, cat)| {
                        let text = cat.2;
                        view! {
                            <label class="check"><input type="checkbox" prop:checked=move || cats.get()[i] on:change=move |ev| { let on = event_target_checked(&ev); set_cats.update(|c| c[i] = on); set_cats_err.set(String::new()); } />{text}</label>
                        }
                    }).collect_view()}
                </fieldset>
                <p class="field-error" id="a-cats-err">{move || cats_err.get()}</p>
                <div class="row" style="margin-top:8px;">
                    <button class="btn" type="button" disabled=move || busy() || loading.get() on:click=move |_| save_details(false)>{move || if saving.get() { "Saving..." } else { "Save details" }}</button>
                </div>
                <p class="toast" role="status" aria-live="polite">{move || save_msg.get()}</p>

                <h3 class="account-sub">"Your documents"</h3>
                <label for="p-files">"Proof documents (PDF, JPG, or PNG)"</label>
                <input id="p-files" type="file" multiple accept=".pdf,.jpg,.jpeg,.png,application/pdf,image/jpeg,image/png" disabled=move || busy() on:change=on_files_chosen />
                <p class="note">"Each file must be 10 MB or smaller. Files are saved to your account, so you can add more on another visit."</p>
                <Show when=move || uploading.get()>
                    <p class="toast" role="status">"Uploading..."</p>
                </Show>
                <ul class="upload-results" aria-live="polite">
                    {move || upload_results.get().into_iter().map(|r| {
                        let class = if r.ok { "upload-ok" } else { "upload-bad" };
                        view! { <li class=class><span class="fname">{r.name}</span>" — "{r.message}</li> }
                    }).collect_view()}
                </ul>

                <h4 class="account-sub">"Files you have uploaded"</h4>
                <Show when=move || loading.get()>
                    <p class="note" role="status">"Loading your files..."</p>
                </Show>
                <Show when=move || !files_error.get().is_empty()>
                    <p class="field-error" role="alert">{move || files_error.get()}</p>
                    <button class="btn" type="button" disabled=move || loading.get() on:click=move |_| load_account(token.get_untracked(), true)>"Try again"</button>
                </Show>
                <Show when=move || files_loaded.get() && files.get().is_empty() && files_error.get().is_empty()>
                    <p class="note empty-state">"No documents uploaded yet. Choose a PDF, JPG, or PNG above to add your first proof document."</p>
                </Show>
                <ul class="file-list">
                    {move || files.get().into_iter().map(|f| {
                        let id = f.id.clone();
                        let fname = f.name.clone();
                        let id_for_busy = StoredValue::new(f.id.clone());
                        let mut meta = Vec::new();
                        if let Some(size) = f.size { meta.push(format_size(size)); }
                        if !f.uploaded_at.is_empty() { meta.push(format!("Uploaded {}", format_date(&f.uploaded_at))); }
                        if submitted.get() { meta.push(if f.submitted { "Submitted".to_string() } else { "Not submitted yet".to_string() }); }
                        let meta = meta.join(" · ");
                        let can_open = !f.id.is_empty();
                        view! {
                            <li class="file-row">
                                <div class="file-info">
                                    <span class="fname">{f.name}</span>
                                    <span class="file-meta">{meta}</span>
                                </div>
                                <Show when=move || can_open>
                                    <button class="btn" type="button" disabled=move || busy() aria-label=format!("Open {}", fname) on:click={
                                        let id = id.clone();
                                        let fname = fname.clone();
                                        move |_| open_file(id.clone(), fname.clone())
                                    }>{move || if opening.get() == id_for_busy.get_value() { "Opening..." } else { "Open" }}</button>
                                </Show>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <p class="toast" role="status" aria-live="polite">{move || file_msg.get()}</p>

                <div class="row" style="margin-top:16px;">
                    <button class="btn" type="button" disabled=move || busy() || loading.get() || submit_done() on:click=submit_review>
                        {move || if submit_done() { "Submitted" } else if submitting.get() { "Submitting..." } else { "Submit for Review" }}
                    </button>
                </div>
                <p class="toast" role="status" aria-live="polite">{move || submit_msg.get()}</p>
                <p class="note">"This sends your details and documents to the Company. Sending them does not authorize a wallet and does not accept a subscription."</p>
                </div>
            </Show>
            </div>
        </section>
    }
}

#[component]
fn App() -> impl IntoView {
    let (page, set_page) = signal(page_from_hash());
    let ui = SessionUi::new();
    provide_context(ui);
    // Check a saved session with the worker, so the header falls back to Sign In when it has expired.
    if !saved_token().is_empty() {
        spawn_local(async move {
            if let Err(e) = api_files(&saved_token()).await {
                if e.is_auth() {
                    forget_token();
                    ui.signed_in.set(false);
                }
            }
        });
    }
    // Header requests that change the page: show the account area, or start the intake, on Home.
    Effect::new(move |prev: Option<(u32, u32)>| {
        let a = ui.account_request.get();
        let i = ui.intake_request.get();
        if let Some((pa, pi)) = prev {
            if a != pa || i != pi {
                set_page.set("home");
                push_page_hash("home");
            }
        }
        (a, i)
    });
    let on_location = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        set_page.set(page_from_hash());
    });
    if let Some(window) = web_sys::window() {
        let _ = window
            .add_event_listener_with_callback("hashchange", on_location.as_ref().unchecked_ref());
        let _ = window
            .add_event_listener_with_callback("popstate", on_location.as_ref().unchecked_ref());
    }
    // The app lives for the lifetime of the page, so keep the listener.
    on_location.forget();
    view! {
        <style>{CSS}</style>
        <SiteNav page=page set_page=set_page />
        <SignInPanel />
        <div class="wrap">
            <header class="site">
                <img class="logo" src="/sts-logo.png" width="150" height="150" alt="Supply Shock Treasury crest" />
                <div class="brand">
                    <h1>"SUPPLY SHOCK TREASURY, INC."</h1>
                    <p class="sub">"Florida For-Profit Corporation | Doc. No. P26000053379 | EIN 43-2801485 | DeFuniak Springs, FL."</p>
                </div>
            </header>


            <Show when=move || page.get() == "documents">
                <DocumentsPage />
            </Show>

            <Show when=move || page.get() == "contact">
                <ContactPage />
            </Show>

            <Show when=move || page.get() == "home">
            <section class="alert">
                <div class="tri"></div>
                <div>
                    <h2>"12-Month Hold"</h2>
                    <p>"SST is a restricted security. It must be held for 12 months from the date the Company accepts the subscription, under Rule 144. The year is the floor. After that, a transfer still needs the Company right of first refusal, a transfer joinder, and an authorized XRP Ledger wallet. RequireAuth is on. A random wallet cannot hold SST."</p>
                </div>
            </section>

            <section class="card">
                <h2>"On-Chain Verification"</h2>
                <div class="net">"Network: XRP Ledger only"</div>
                <p>"These addresses are on the XRP Ledger. A payment on any other network cannot be recovered."</p>
                <div class="row"><strong>"Token Currency Code: "</strong><span class="mono">"SST"</span><span>"(Fixed Supply: 12,500,000 SST)"</span></div>
                <div>
                    <strong>"Official SST Issuer Account - XRP Ledger"</strong>
                    <div class="row">
                        <span class="mono">{ISSUER}</span>
                        <CopyButton value=ISSUER.to_string() label="Copy" />
                        <a class="btn" href=format!("https://xrpscan.com/account/{ISSUER}") target="_blank" rel="noopener noreferrer">"View on XRPScan"</a>
                    </div>
                </div>
                <p>"On-Chain Compliance Controls: RequireAuth and Allow Trust Line Clawback Enabled. Zero Public Exchange or DEX Pools."</p>
                <div>
                    <strong>"RLUSD Receivable - XRP Ledger only"</strong>
                    <div class="pay">
                        <div>
                            <div class="row"><span class="mono">{RLUSD}</span><CopyButton value=RLUSD.to_string() label="Copy" /></div>
                            <p class="qrcap">"Scan on the XRP Ledger only."</p>
                        </div>
                        <div class="qrbox">
                            <img src=RLUSD_QR alt="QR for the XRP Ledger RLUSD receivable" />
                        </div>
                    </div>
                </div>
                <p>"RLUSD must be the XRP Ledger RLUSD. RLUSD on any other network is not a payment."</p>
            </section>

            <section class="alert">
                <div class="tri"></div>
                <div>
                    <h2>"Where SST Can Be Sent"</h2>
                    <p>"Network is the XRP Ledger. SST cannot be transferred to just any wallet. RequireAuth is on. The Company can issue or transfer SST only to an XRP Ledger r-address it has reviewed and authorized. An exchange deposit address, a custodial account you do not control, a DEX address, or any wallet that has not been authorized cannot hold SST. Name that wallet in the eligibility section. If the Company later accepts you, it authorizes that wallet before any tokens are sent. Sending RLUSD on the XRP Ledger is an offer. It is not acceptance."</p>
                </div>
            </section>

                        <h2 class="section-title">"Use of Proceeds"</h2>
            <p class="note">"Targets if the full $5,000,000 is raised. Same dollars as the Private Placement Memorandum. Targets, not a budget lock. The Board may reallocate among these disclosed categories only."</p>
            <div class="grid">
                <article class="card tile"><h3>"Debt-Free Real Estate"</h3><div class="pct">"42.45%"</div><p>"$2,122,500. Florence, Alabama headquarters, income-producing residential and commercial property, and the DeFuniak Springs hub. Debt-free title."</p></article>
                <article class="card tile"><h3>"Commercial Loan Pool"</h3><div class="pct">"17.00%"</div><p>"$850,000. Self-funded commercial, business-purpose loans secured by digital assets, target initial loan-to-value 50% or less, 72-hour margin-call cure."</p></article>
                <article class="card tile"><h3>"Digital Asset Reserve"</h3><div class="pct">"18.25%"</div><p>"$912,500. Digital asset and crypto holdings reserve, held in offline cold storage."</p></article>
                <article class="card tile"><h3>"Lending-Portal Build and Audit"</h3><div class="pct">"8.00%"</div><p>"$400,000. Build and security audit of the Rust lending portal."</p></article>
                <article class="card tile"><h3>"Working Capital"</h3><div class="pct">"3.00%"</div><p>"$150,000. Counsel, CPA, and staff: outside counsel on retainer, a certified public accountant, and payroll and payroll taxes for employees."</p></article>
                <article class="card tile"><h3>"Validator and Node Stakes"</h3><div class="pct">"8.00%"</div><p>"$400,000. Allocated to buying and running the nodes: Cosmos ATOM, XDC, and Flare FLR."</p></article>
                <article class="card tile"><h3>"Hardware, Counsel, and Filings"</h3><div class="pct">"2.00%"</div><p>"$100,000. Enterprise hardware, securities counsel, Form D, Blue Sky, and closings."</p></article>
            </div>
            <div class="ops">
                <span class="chip">"Year 1 officer W-2  "<b>"$65,000 | 1.30%"</b></span>
            </div>

            <Portal />

            <footer class="disclaimer">
                <div class="xrow">
                    <a class="xlink" href="https://x.com/SupplyShockTR" target="_blank" rel="noopener noreferrer">
                        <svg class="xmark" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M18.244 2.25h3.308l-7.227 8.26 8.502 11.24H16.17l-4.714-6.231-5.401 6.231H2.744l7.727-8.835L1.254 2.25H8.08l4.253 5.622L18.244 2.25zm-1.161 17.52h1.833L7.084 4.126H5.117z"/></svg>
                        "@SupplyShockTR"
                    </a>
                </div>
                <p>"SEC Regulation D, Rule 506(c). SST tokens are restricted non-voting securities. They have not been registered under the Securities Act of 1933 or any state securities law. They are not common stock and do not convert into common stock. They are not listed on any public exchange or decentralized exchange. SST must be held for 12 months under Rule 144. This offering is made only to verified accredited investors. You may lose your entire investment. Funds may be spent as soon as a subscription is accepted. The SEC has not approved or disapproved this offering. Any representation to the contrary is a criminal offense."</p>
                <p>"Supply Shock Treasury, Inc. | P26000053379 | EIN 43-2801485 | DeFuniak Springs, Florida"</p>
            </footer>
            </Show>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Warn);
    mount_to_body(App);
}
