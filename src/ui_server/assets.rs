//! The page, its stylesheet and its script modules, embedded in the binary: no
//! framework, no build step and no resource from another origin.

use super::reply::Reply;
use super::routes::Asset;

const PAGE: &str = include_str!("assets/index.html");
const STYLESHEET: &str = include_str!("assets/app.css");
const SCRIPT: &str = include_str!("assets/app.js");

/// The script modules, by the names `routes::MODULES` lists.
const MODULE_FILES: [(&str, &str); 8] = [
    ("actions.js", include_str!("assets/actions.js")),
    ("instances.js", include_str!("assets/instances.js")),
    ("logs.js", include_str!("assets/logs.js")),
    ("panel.js", include_str!("assets/panel.js")),
    ("removal.js", include_str!("assets/removal.js")),
    ("services.js", include_str!("assets/services.js")),
    ("state.js", include_str!("assets/state.js")),
    ("view.js", include_str!("assets/view.js")),
];

fn module_source(name: &str) -> &'static str {
    MODULE_FILES
        .iter()
        .find(|(module, _)| *module == name)
        .map_or("", |(_, source)| source)
}

/// The answer for an embedded file.
pub fn reply_for(asset: Asset) -> Reply {
    match asset {
        Asset::Page => Reply::file("text/html; charset=utf-8", PAGE),
        Asset::Stylesheet => Reply::file("text/css; charset=utf-8", STYLESHEET),
        Asset::Script => Reply::file("text/javascript; charset=utf-8", SCRIPT),
        Asset::Module(name) => Reply::file("text/javascript; charset=utf-8", module_source(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::routes::MODULES;
    use super::*;

    #[test]
    fn should_load_nothing_from_another_origin_and_no_inline_code() {
        let page = PAGE.to_ascii_lowercase();

        assert!(!page.contains("http://") && !page.contains("https://"));
        assert!(!page.contains("<style") && !page.contains("style="));
        assert!(!page.contains("onclick") && !page.contains("javascript:"));
        for (_, source) in MODULE_FILES.iter().chain([&("app.js", SCRIPT)]) {
            assert!(!source.contains("innerHTML") && !source.contains("outerHTML"));
            assert!(!source.contains("insertAdjacentHTML") && !source.contains("document.write"));
            assert!(!source.contains("eval(") && !source.contains("new Function"));
        }
        assert!(!STYLESHEET.contains("url("));
        assert!(!STYLESHEET.contains("@import"));
    }

    #[test]
    fn should_hold_the_banner_and_the_unreachable_notice() {
        assert!(PAGE.contains("lang=\"fr\""));
        assert!(module_source("state.js").contains("ne répond plus"));
        assert!(module_source("state.js").contains("X-Devslot-UI"));
    }

    #[test]
    fn should_embed_a_file_for_every_routed_module() {
        for name in MODULES {
            assert!(!module_source(name).is_empty(), "{name} is not embedded");
        }
        assert_eq!(MODULE_FILES.len(), MODULES.len());
    }
}
