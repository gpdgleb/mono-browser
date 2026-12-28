//! Network filtering. Match inexpensive WebView2 patterns first, then verify the
//! canonical host so that "notdoubleclick.net" and query strings cannot match.
use crate::{engine::Event, enqueue};
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{w, Interface, Result, HSTRING, PWSTR},
    Win32::Foundation::HWND,
};

const DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "google-analytics.com",
    "googletagmanager.com",
    "analytics.google.com",
    "adtrafficquality.google",
    "adform.net",
    "adnxs.com",
    "adroll.com",
    "adsrvr.org",
    "adsafeprotected.com",
    "amazon-adsystem.com",
    "advertising.com",
    "adzerk.net",
    "ads-twitter.com",
    "adtechus.com",
    "adtech.de",
    "adcolony.com",
    "bidswitch.net",
    "bluekai.com",
    "casalemedia.com",
    "chartbeat.com",
    "chartbeat.net",
    "connect.facebook.net",
    "criteo.com",
    "criteo.net",
    "demdex.net",
    "dotomi.com",
    "everesttech.net",
    "exelator.com",
    "flashtalking.com",
    "fullstory.com",
    "hotjar.com",
    "hotjar.io",
    "indexww.com",
    "krxd.net",
    "lijit.com",
    "mathtag.com",
    "media.net",
    "moatads.com",
    "mookie1.com",
    "bam.nr-data.net",
    "omtrdc.net",
    "openx.net",
    "outbrain.com",
    "pubmatic.com",
    "quantcount.com",
    "quantserve.com",
    "rlcdn.com",
    "rubiconproject.com",
    "scorecardresearch.com",
    "serving-sys.com",
    "sharethrough.com",
    "smartadserver.com",
    "snap.licdn.com",
    "taboola.com",
    "teads.tv",
    "turn.com",
    "yieldmo.com",
    "zedo.com",
    "bat.bing.com",
    "clarity.ms",
    "analytics.tiktok.com",
    "px.ads.linkedin.com",
    "analytics.twitter.com",
    "analytics.pinterest.com",
    "an.yandex.ru",
    "an.yandex.com",
    "mc.yandex.ru",
    "mc.yandex.com",
    "yandexadexchange.net",
    "top-fwz1.mail.ru",
    "top.mail.ru",
    "ad.mail.ru",
    "r.mradx.net",
    "adriver.ru",
    "adfox.ru",
    "adfox.yandex.ru",
    "ads.betweendigital.com",
    "begun.ru",
    "counter.yadro.ru",
    "tns-counter.ru",
    "top100.rambler.ru",
    "relap.io",
    "rtbhouse.com",
    "webvisor.org",
    "webvisor.com",
    "ads.vk.com",
    "ads.vk.ru",
    "ads.yahoo.com",
    "ads.reddit.com",
    "analytics.reddit.com",
];

pub type Rules = Rc<RefCell<Policy>>;
#[derive(Default)]
pub struct Policy {
    enabled: bool,
    exceptions: HashSet<String>,
}
impl Policy {
    pub fn from_prefs(data: &Value) -> Self {
        let exceptions = data["allow"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect();
        Self {
            enabled: data["shield"] != false,
            exceptions,
        }
    }
    fn blocks(&self, site: &str, url: &str) -> bool {
        if !self.enabled || self.exceptions.contains(site) {
            return false;
        }
        let target = host(url);
        DOMAINS.iter().any(|d| {
            target == *d
                || target
                    .strip_suffix(d)
                    .is_some_and(|prefix| prefix.ends_with('.'))
        })
    }
}
fn host(url: &str) -> &str {
    let Some((_, rest)) = url.split_once("://") else {
        return "";
    };
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("");
    if authority.starts_with('[') {
        return authority.split_inclusive(']').next().unwrap_or("");
    }
    authority
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches('.')
}
pub fn count() -> usize {
    DOMAINS.len()
}
pub unsafe fn install(
    hwnd: HWND,
    id: u64,
    web: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    rules: Rules,
) -> Result<()> {
    let mut token = 0;
    let site = Rc::new(RefCell::new(String::new()));
    let start = site.clone();
    let hits = Rc::new(Cell::new(0u64));
    let reset = hits.clone();
    web.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut p = PWSTR::null();
                args.Uri(&mut p)?;
                *start.borrow_mut() = host(&take_pwstr(p)).to_owned();
                reset.set(0);
                enqueue(
                    hwnd,
                    Event::Notify(json!({"event":"blocked","id":id,"count":0})),
                );
            }
            Ok(())
        })),
        &mut token,
    )?;
    let modern = web.cast::<ICoreWebView2_22>().ok();
    for domain in DOMAINS {
        let pattern = HSTRING::from(format!("*://*{domain}*"));
        if let Some(v) = &modern {
            v.AddWebResourceRequestedFilterWithRequestSourceKinds(
                &pattern,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        } else {
            web.AddWebResourceRequestedFilter(&pattern, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        }
    }
    let env = env.clone();
    web.add_WebResourceRequested(
        &WebResourceRequestedEventHandler::create(Box::new(move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut p = PWSTR::null();
            a.Request()?.Uri(&mut p)?;
            let url = take_pwstr(p);
            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
            a.ResourceContext(&mut ctx)?;
            if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && host(&url) == *site.borrow() {
                return Ok(());
            }
            if rules.borrow().blocks(&site.borrow(), &url) {
                let reply = env.CreateWebResourceResponse(
                    None,
                    403,
                    w!("Blocked by Mono"),
                    w!("Cache-Control: no-store\r\nContent-Type: text/plain"),
                )?;
                a.SetResponse(&reply)?;
                hits.set(hits.get() + 1);
                enqueue(
                    hwnd,
                    Event::Notify(json!({"event":"blocked","id":id,"count":hits.get()})),
                );
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_boundary() {
        let policy = Policy::from_prefs(&json!({}));
        for url in [
            "https://doubleclick.net/p",
            "https://ad.doubleclick.net.:443/js",
            "https://x@mc.yandex.ru/",
        ] {
            assert!(policy.blocks("site.test", url))
        }
        for url in [
            "https://notdoubleclick.net/",
            "https://doubleclick.net.example/",
            "https://site.test/?mc.yandex.ru",
            "https://mc.yandex.ru@site.test/",
        ] {
            assert!(!policy.blocks("site.test", url))
        }
    }
    #[test]
    fn exceptions() {
        let policy = Policy::from_prefs(&json!({"allow":["site.test"]}));
        assert!(!policy.blocks("site.test", "https://mc.yandex.ru/"));
        assert!(policy.blocks("a.site.test", "https://mc.yandex.ru/"));
        assert!(!Policy::from_prefs(&json!({"shield":false}))
            .blocks("site.test", "https://mc.yandex.ru/"));
        assert_eq!(host("https://[::1]:4000/test"), "[::1]");
    }
}
