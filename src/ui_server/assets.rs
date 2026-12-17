//! The page and its two files, embedded in the binary: no framework, no build
//! step and no resource from another origin.

use super::reply::Reply;
use super::routes::Asset;

const PAGE: &str = include_str!("assets/index.html");
const STYLESHEET: &str = include_str!("assets/app.css");
const SCRIPT: &str = include_str!("assets/app.js");

/// The answer for an embedded file.
pub fn reply_for(asset: Asset) -> Reply {
    match asset {
        Asset::Page => Reply::file("text/html; charset=utf-8", PAGE),
        Asset::Stylesheet => Reply::file("text/css; charset=utf-8", STYLESHEET),
        Asset::Script => Reply::file("text/javascript; charset=utf-8", SCRIPT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_load_nothing_from_another_origin_and_no_inline_code() {
        let page = PAGE.to_ascii_lowercase();

        assert!(!page.contains("http://") && !page.contains("https://"));
        assert!(!page.contains("<style") && !page.contains("style="));
        assert!(!page.contains("onclick") && !page.contains("javascript:"));
        assert!(!SCRIPT.contains("innerHTML") && !SCRIPT.contains("outerHTML"));
        assert!(!SCRIPT.contains("insertAdjacentHTML") && !SCRIPT.contains("document.write"));
        assert!(!STYLESHEET.contains("url("));
        assert!(!STYLESHEET.contains("@import"));
    }

    #[test]
    fn should_hold_the_banner_and_the_unreachable_notice() {
        assert!(PAGE.contains("lang=\"fr\""));
        assert!(SCRIPT.contains("ne répond plus"));
        assert!(SCRIPT.contains("X-Devslot-UI"));
    }
}
