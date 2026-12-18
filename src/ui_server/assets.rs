//! The page, its script and its stylesheet, embedded in the binary: the bundle
//! built from `ui/`, that `build.rs` copies from `ui/dist`, and no resource
//! from another origin.

use super::reply::Reply;
use super::routes::Asset;

const PAGE: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_index.html"));
const STYLESHEET: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_app.css"));
const SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/ui_app.js"));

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

    const NOT_BUILT_PAGE: &str = include_str!("not_built.html");

    #[test]
    fn should_load_nothing_from_another_origin_and_no_inline_code() {
        for page in [PAGE, NOT_BUILT_PAGE] {
            let page = page.to_ascii_lowercase();

            assert!(!page.contains("http://") && !page.contains("https://"));
            assert!(!page.contains("<style") && !page.contains("style="));
            assert!(!page.contains("onclick") && !page.contains("javascript:"));
            assert_eq!(
                page.matches("<script").count(),
                page.matches("src=\"/assets/app.js\"").count()
            );
            assert!(page.contains("lang=\"fr\""));
        }
    }
}
