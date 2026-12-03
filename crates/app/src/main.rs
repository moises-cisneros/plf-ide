// A release build is a pure GUI program: no console window behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod build;
#[cfg(test)]
mod e2e;
mod files;
mod ide;
mod view;

use std::path::PathBuf;

use gpui_kit::component::highlighter::{LanguageConfig, LanguageRegistry};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

fn register_languages() {
    LanguageRegistry::singleton().register(
        "haskell",
        &LanguageConfig::new(
            "haskell",
            tree_sitter_haskell::LANGUAGE.into(),
            vec![],
            tree_sitter_haskell::HIGHLIGHTS_QUERY,
            "",
            "",
        ),
    );
}

fn main() {
    // `plf-ide <folder>` opens that folder.
    let requested = std::env::args_os().nth(1).map(PathBuf::from);

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            register_languages();
            Theme::change(ThemeMode::Dark, None, cx);
            actions::bind_keys(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(780.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("PLF IDE".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| ide::Ide::new(requested, window, cx))
            })
            .expect("failed to open the main window");
            cx.activate(true);
        });
}
