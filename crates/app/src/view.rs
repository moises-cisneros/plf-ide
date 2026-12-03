//! Layout: toolbar, project tree, editor tabs, problems/console and status.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Editor, Input};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::tree::tree;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use plf_core::Severity;

use crate::actions::*;
use crate::ide::{file_name, Ide, Panel};

const CONSOLE_LINES: usize = 800;
const MONOSPACE: &str = "Consolas";

impl Ide {
    fn button(
        &self,
        id: &'static str,
        label: &'static str,
        tooltip: &'static str,
        cx: &mut Context<Self>,
        on_click: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> Button {
        Button::new(id)
            .small()
            .label(label)
            .tooltip(tooltip)
            .on_click(cx.listener(move |ide, _, window, cx| on_click(ide, window, cx)))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.is_busy();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.button(
                "new-project",
                "New project",
                "Ctrl+Shift+N",
                cx,
                Self::new_project,
            ))
            .child(self.button(
                "open-folder",
                "Open folder",
                "Ctrl+Shift+O",
                cx,
                Self::choose_folder,
            ))
            .child(self.button("new-file", "New file", "Ctrl+N", cx, Self::new_file))
            .child(self.button("open-file", "Open file", "Ctrl+O", cx, Self::choose_file))
            .child(self.button(
                "save",
                "Save",
                "Ctrl+S: save and compile",
                cx,
                |ide, window, cx| ide.save(window, cx),
            ))
            .child(self.button("format", "Format", "Ctrl+Shift+F", cx, Self::format))
            .child(
                self.button("run", "▶ Run", "F5", cx, Self::run)
                    .primary()
                    .disabled(self.building),
            )
            .child(
                self.button("stop", "■ Stop", "Shift+F5", cx, |ide, _, cx| {
                    ide.stop(cx)
                })
                .danger()
                .disabled(!busy),
            )
            .child(
                div()
                    .w(px(280.))
                    .child(Input::new(&self.expression).small()),
            )
            .child(self.button("help", "Shortcuts", "F1", cx, |ide, _, cx| {
                ide.show_help(cx)
            }))
    }

    fn explorer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ide = cx.entity();
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .p_1()
                    .child(self.button(
                        "folder-new",
                        "+ Folder",
                        "New folder",
                        cx,
                        Self::new_folder,
                    ))
                    .child(self.button("rename", "Rename", "F2", cx, Self::rename_entry))
                    .child(self.button(
                        "delete",
                        "Delete",
                        "Move to recycle bin",
                        cx,
                        Self::delete_entry,
                    ))
                    .child(self.button(
                        "refresh",
                        "Refresh",
                        "Reload the folder and open files",
                        cx,
                        |ide, window, cx| ide.sync_with_disk(window, cx),
                    )),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(file_name(&self.project)),
            )
            .child(div().flex_1().min_h_0().child(tree(
                &self.tree,
                move |index, entry, selected, _, _| {
                    let item = entry.item();
                    let path = std::path::PathBuf::from(item.id.as_ref());
                    let is_folder = path.is_dir();
                    let marker = match (is_folder, entry.is_expanded()) {
                        (true, true) => "▾ ",
                        (true, false) => "▸ ",
                        (false, _) => "   ",
                    };
                    let ide = ide.clone();
                    ListItem::new(index)
                        .selected(selected)
                        .pl(px(8. + 14. * entry.depth() as f32))
                        .text_sm()
                        .child(format!("{marker}{}", item.label))
                        // Folders keep the tree's own click, which expands them.
                        .when(!is_folder, |row| {
                            row.on_click(move |_, window, cx| {
                                ide.update(cx, |ide, cx| ide.open_file(&path, window, cx));
                            })
                        })
                },
            )))
    }

    fn tab_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("tabs")
            .flex()
            .overflow_x_scroll()
            .border_b_1()
            .border_color(cx.theme().border)
            .children(self.tabs.iter().enumerate().map(|(index, tab)| {
                let name = file_name(&tab.document.path);
                let title = if tab.dirty {
                    format!("● {name}")
                } else {
                    name
                };
                div()
                    .id(("tab", index))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .text_sm()
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .when(self.active == Some(index), |tab| tab.bg(cx.theme().accent))
                    .on_click(
                        cx.listener(move |ide, _, window, cx| ide.activate(index, window, cx)),
                    )
                    .child(title)
                    .child(
                        Button::new(("close", index))
                            .ghost()
                            .xsmall()
                            .label("×")
                            .on_click(cx.listener(move |ide, _, window, cx| {
                                cx.stop_propagation();
                                ide.close_tab(index, window, cx)
                            })),
                    )
            }))
    }

    fn editor_area(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.active_tab() {
            Some(tab) => Editor::new(&tab.editor)
                .h(relative(1.))
                .bordered(false)
                .into_any_element(),
            None => div()
                .p_4()
                .text_color(cx.theme().muted_foreground)
                .child("Open a file from the tree, or press Ctrl+N to create one.")
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.tab_strip(cx))
            .child(div().flex_1().min_h_0().font_family(MONOSPACE).child(body))
    }

    fn panel_button(
        &self,
        id: &'static str,
        label: String,
        panel: Panel,
        cx: &mut Context<Self>,
    ) -> Button {
        let button =
            Button::new(id)
                .small()
                .label(label)
                .on_click(cx.listener(move |ide, _, _, cx| {
                    ide.panel = panel;
                    cx.notify();
                }));
        if self.panel == panel {
            button.primary()
        } else {
            button.ghost()
        }
    }

    fn problems(&self, cx: &mut Context<Self>) -> AnyElement {
        let found = self
            .active_tab()
            .map(|tab| tab.diagnostics.clone())
            .unwrap_or_default();
        if found.is_empty() {
            return div()
                .p_2()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("No problems. Press Ctrl+S to compile.")
                .into_any_element();
        }
        div()
            .id("problems")
            .size_full()
            .overflow_y_scroll()
            .children(found.into_iter().enumerate().map(|(index, problem)| {
                let (label, color) = match problem.severity {
                    Severity::Error => ("Error", cx.theme().danger),
                    Severity::Warning => ("Warning", cx.theme().warning),
                };
                let heading = format!(
                    "{label}  {}:{}:{}",
                    file_name(&problem.file),
                    problem.line,
                    problem.column
                );
                let message = problem.message.clone();
                div()
                    .id(("problem", index))
                    .px_2()
                    .py_1()
                    .text_sm()
                    .cursor_pointer()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .hover(|row| row.bg(cx.theme().accent))
                    .on_click(
                        cx.listener(move |ide, _, window, cx| ide.go_to(&problem, window, cx)),
                    )
                    .child(div().text_color(color).child(heading))
                    .child(
                        div()
                            .font_family(MONOSPACE)
                            .children(message.lines().map(|line| div().child(line.to_string()))),
                    )
            }))
            .into_any_element()
    }

    fn console_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let total = self.console.lines().count();
        let lines = self
            .console
            .lines()
            .skip(total.saturating_sub(CONSOLE_LINES))
            .map(|line| div().min_h(px(18.)).child(line.to_string()));
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .id("console")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.console_scroll)
                    .p_2()
                    .text_sm()
                    .font_family(MONOSPACE)
                    .children(lines),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .p_1()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.program_input).small()),
                    )
                    .child(
                        self.button(
                            "send",
                            "Send",
                            "Send the line to the program",
                            cx,
                            Self::send_input,
                        )
                        .disabled(self.program.is_none()),
                    )
                    .child(
                        self.button("eof", "End input", "Send end-of-file", cx, |ide, _, cx| {
                            ide.end_input(cx)
                        })
                        .disabled(self.program.is_none()),
                    )
                    .child(self.button(
                        "copy",
                        "Copy output",
                        "Copy to clipboard",
                        cx,
                        |ide, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(ide.console.clone()))
                        },
                    )),
            )
            .into_any_element()
    }

    fn bottom_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.active_tab().map_or(0, |tab| tab.diagnostics.len());
        let body = match self.panel {
            Panel::Problems => self.problems(cx),
            Panel::Console => self.console_view(cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .gap_1()
                    .p_1()
                    .child(self.panel_button(
                        "show-problems",
                        format!("Problems ({count})"),
                        Panel::Problems,
                        cx,
                    ))
                    .child(self.panel_button("show-console", "Output".into(), Panel::Console, cx)),
            )
            .child(div().flex_1().min_h_0().child(body))
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let location = self.active_tab().map(|tab| {
            let position = tab.editor.read(cx).cursor_position();
            format!(
                "{}  Ln {}, Col {}",
                tab.document.path.display(),
                position.line + 1,
                position.character + 1
            )
        });
        let status = self.status.lines().next().unwrap_or_default().to_string();
        div()
            .flex()
            .justify_between()
            .gap_4()
            .px_2()
            .py_1()
            .text_xs()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(status)
            .child(location.unwrap_or_default())
    }

    pub fn show_help(&mut self, cx: &mut Context<Self>) {
        let table: String = SHORTCUTS
            .iter()
            .map(|(keys, action)| format!("{keys:<18} {action}\n"))
            .collect();
        self.console.clear();
        self.append_console(&table);
        self.panel = Panel::Console;
        cx.notify();
    }
}

impl Render for Ide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let explorer = self.explorer(cx).into_any_element();
        let editor = self.editor_area(cx).into_any_element();
        let bottom = self.bottom_panel(cx).into_any_element();

        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|ide, _: &NewFile, window, cx| ide.new_file(window, cx)))
            .on_action(cx.listener(|ide, _: &NewFolder, window, cx| ide.new_folder(window, cx)))
            .on_action(cx.listener(|ide, _: &NewProject, window, cx| ide.new_project(window, cx)))
            .on_action(cx.listener(|ide, _: &OpenFile, window, cx| ide.choose_file(window, cx)))
            .on_action(cx.listener(|ide, _: &OpenFolder, window, cx| ide.choose_folder(window, cx)))
            .on_action(cx.listener(|ide, _: &Save, window, cx| ide.save(window, cx)))
            .on_action(cx.listener(|ide, _: &SaveAll, window, cx| ide.save_all(window, cx)))
            .on_action(cx.listener(|ide, _: &CloseTab, window, cx| {
                if let Some(index) = ide.active {
                    ide.close_tab(index, window, cx)
                }
            }))
            .on_action(cx.listener(|ide, _: &NextTab, window, cx| {
                if let Some(index) = ide.active {
                    ide.activate((index + 1) % ide.tabs.len(), window, cx)
                }
            }))
            .on_action(cx.listener(|ide, _: &RenameEntry, window, cx| ide.rename_entry(window, cx)))
            .on_action(cx.listener(|ide, _: &DeleteEntry, window, cx| ide.delete_entry(window, cx)))
            .on_action(cx.listener(|ide, _: &Run, window, cx| ide.run(window, cx)))
            .on_action(cx.listener(|ide, _: &Stop, _, cx| ide.stop(cx)))
            .on_action(cx.listener(|ide, _: &Format, window, cx| ide.format(window, cx)))
            .on_action(cx.listener(|ide, _: &ShowHelp, _, cx| ide.show_help(cx)))
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.toolbar(cx))
            .child(
                div().flex_1().min_h_0().child(
                    h_resizable("main")
                        .child(
                            resizable_panel()
                                .size(px(260.))
                                .size_range(px(160.)..px(600.))
                                .child(explorer),
                        )
                        .child(
                            resizable_panel().child(
                                v_resizable("work")
                                    .child(resizable_panel().child(editor))
                                    .child(
                                        resizable_panel()
                                            .size(px(260.))
                                            .size_range(px(100.)..px(600.))
                                            .child(bottom),
                                    ),
                            ),
                        ),
                ),
            )
            .child(self.status_bar(cx))
    }
}
