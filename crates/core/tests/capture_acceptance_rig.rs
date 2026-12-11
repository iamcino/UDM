//! Acceptance-case index for browser-rig legs that cannot honestly run on the
//! current disconnected-console machine. These tests are the staging record,
//! not passes: each ignored case names the evidence required to close it.

/// A18: binding the capture WebSocket to loopback must not trigger a Windows
/// Firewall prompt. The mechanizable half is binding exactly to loopback; the
/// first-use no-prompt observation remains rig evidence.
#[test]
fn a18_first_ws_bind_uses_loopback_without_a_firewall_prompt() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    assert_eq!(listener.local_addr().unwrap().ip().to_string(), "127.0.0.1");
}

macro_rules! rig_case {
    ($name:ident, $reason:literal) => {
        #[test]
        #[ignore = $reason]
        fn $name() {}
    };
}

rig_case!(a19_cookie_session_download_with_context_on, "NOT RUN: real-browser rig blocked by console session Disc; close on Edge+Zen rig with server log and exact bytes");
rig_case!(a20_cookie_session_download_with_context_off, "NOT RUN: real-browser rig blocked by console session Disc; close on Edge+Zen rig proving no Cookie reaches UDM");
rig_case!(a23_chromium_leave_continues_browser_download, "NOT RUN: Chromium rig blocked by console session Disc; close on Edge/Chrome with no cancel or second request");
rig_case!(a24_chromium_verdict_timeout_suggests_and_keeps_browser_copy, "NOT RUN: Chromium rig blocked by console session Disc; close on Edge/Chrome with stalled UDM");
rig_case!(a25_gecko_blocking_take_creates_no_browser_download_entry, "NOT RUN: Gecko rig blocked by console session Disc; close on Zen/Firefox");
rig_case!(a26_return_reissues_one_browser_download_with_context, "NOT RUN: real-browser rig blocked by console session Disc; extension unit evidence exists but browser leg closes on Edge+Zen");
rig_case!(a27_discard_has_no_task_no_reissue_and_sent_html_final_state, "NOT RUN: real-browser rig blocked by console session Disc; D7 is implemented and this leg closes on Edge+Zen with no task/no reissue/final sent.html state");
rig_case!(a30_typed_url_tab_shows_sent_html_live_status, "NOT RUN: real-browser rig blocked by console session Disc; D7 is implemented and this leg closes with UX-ACTION-01/TEXT-02/CONTRAST-01/FOCUS-01 evidence");
rig_case!(a32_offer_verdict_ws_latency_p95, "NOT RUN: latency rig blocked by console session Disc; close with 100 warm offers and p95 <=150 ms");
