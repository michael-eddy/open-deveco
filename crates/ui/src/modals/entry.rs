//! Project tree edits live next to the affected row.
use crate::{
    controls::{confirm_delete, selected_input},
    store,
};
use nsh_base::theme;
use nsh_core::prelude::*;

fn stem_end(name: &str) -> u32 {
    let stem = name
        .rsplit_once('.')
        .filter(|(s, _)| !s.is_empty())
        .map_or(name, |(s, _)| s);
    stem.encode_utf16().count() as u32
}

pub(crate) fn field(depth: usize, rename: bool) -> impl IntoElement {
    let cancel = if rename {
        store::cancel_rename_tab as fn()
    } else {
        store::cancel_new_entry
    };
    let commit = if rename {
        store::commit_rename_tab as fn()
    } else {
        store::commit_new_entry
    };
    let error = if rename {
        store::rename_error as fn() -> Option<SharedString>
    } else {
        store::new_entry_error
    };
    let error_detail = if rename {
        store::rename_error_detail as fn() -> Option<SharedString>
    } else {
        store::new_entry_error_detail
    };
    let details_open = signal(false);
    let draft = if rename {
        store::rename_draft as fn() -> String
    } else {
        store::new_entry_draft
    };
    let edit = if rename {
        store::set_rename_draft as fn(String)
    } else {
        store::set_new_entry_draft
    };
    let placeholder = if rename {
        match store::tree_ops::active_edit() {
            Some(store::tree_ops::Edit::Move) => "explorer.destination_placeholder",
            Some(_) => "explorer.name_placeholder",
            None => "modals.rename_placeholder",
        }
    } else if store::new_entry_is_dir() {
        "modals.new_folder_placeholder"
    } else {
        "modals.new_file_placeholder"
    };
    let name = draft();
    let (input, field) = selected_input(name.clone(), stem_end(&name));
    // Cascading context menus restore focus as they close. Hand it to the
    // field after that render, once the inline row has been mounted.
    nsh_core::element::after_render(move || input.focus());
    let closed = signal(false);
    nsh_core::element::on_key_with(
        "escape",
        nsh_core::element::KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| {
            closed.set(true);
            cancel();
        },
    );
    input.on_focus_out(move || {
        if closed.get_untracked() {
            return;
        }
        closed.set(true);
        if draft().trim().is_empty() || error().is_some() {
            cancel();
            return;
        }
        commit();
        if let Some(message) = error() {
            // On Enter the field retains focus for correction. After a blur
            // report failed disk writes without trapping the next tree action.
            store::set_status_custom(message);
            cancel();
        }
    });
    view()
        .w_full()
        .min_w(px(0.))
        .flex_col()
        .pl(px((depth as f32 * 18. + 18.).min(96.)))
        .child(
            field
                .test_id("tree-edit")
                .auto_focus(false)
                .submit_behavior(SubmitBehavior::Submit)
                .h(px(23.))
                .w_full()
                .placeholder(move || {
                    if !rename && let Some(ext) = store::template_extension() {
                        return format!("{}.{}", nsh_core::t!("customization.name"), ext);
                    }
                    nsh_core::t!(placeholder)
                })
                .label(crate::i18n::tr(placeholder))
                .on_change(move |value: &str| {
                    details_open.set(false);
                    edit(value.to_owned());
                })
                .on_submit(move |_: &str| {
                    closed.set(true);
                    details_open.set(false);
                    commit();
                    if error().is_some() {
                        closed.set(false)
                    }
                }),
        )
        .child(when(
            move || error().is_some(),
            move || {
                view()
                    .w_full()
                    .min_w(px(0.))
                    .flex_col()
                    .gap_0p5()
                    .child(
                        text(move || error().unwrap_or_default())
                            .w_full()
                            .text_size(px(12.))
                            .text_color(|| theme().destructive),
                    )
                    .child(when(
                        move || error_detail().is_some(),
                        move || {
                            view()
                                .w_full()
                                .min_w(px(0.))
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    crate::controls::button()
                                        .test_id("tree-edit-error-details")
                                        .self_start()
                                        .on_press(move || details_open.update(|v| *v = !*v))
                                        .child(
                                            text(move || {
                                                nsh_core::t!(if details_open.get() {
                                                    "status.err_hide_details"
                                                } else {
                                                    "status.err_show_details"
                                                })
                                            })
                                            .text_size(px(11.))
                                            .text_color(|| theme().muted_foreground),
                                        ),
                                )
                                .child(when(
                                    move || details_open.get(),
                                    move || {
                                        text(move || error_detail().unwrap_or_default())
                                            .w_full()
                                            .text_size(px(11.))
                                            .text_color(|| theme().muted_foreground)
                                    },
                                ))
                        },
                    ))
            },
        ))
}

pub(crate) fn delete(anchor: ElementRef, rel: &str) -> impl IntoElement + use<> {
    let rel = store::tree_ops::delete_list(rel);
    let message = format!(
        "{}{rel}{}",
        nsh_core::t!("modals.delete_confirm_prefix"),
        nsh_core::t!("modals.delete_confirm_suffix")
    );
    confirm_delete(
        anchor,
        message,
        store::commit_delete_entry,
        store::cancel_delete_entry,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn select_stem_in_utf16() {
        for (name, end) in [
            (".gitignore", 10),
            ("书📚.ets", 3),
            ("main.test.ts", 9),
            ("LICENSE", 7),
        ] {
            assert_eq!(super::stem_end(name), end);
        }
    }

    #[test]
    fn format_entry_error_localizes_target_exists_in_all_locales() -> Result<(), String> {
        use nsh_core::prelude::*;

        const LONG_PATH: &str =
            "/Users/dev/very/long/workspace/path/entry/src/main/ets/pages/Index.ets";
        const WIN_PATH: &str = r"C:\work\deep\dir\pages\Index.ets";

        #[component]
        fn Harness() -> impl IntoElement {
            crate::i18n::init_i18n(crate::LanguageOption::En);
            let output = signal(String::new());
            view()
                .flex_col()
                .child(text(move || output.get()))
                .child(
                    crate::controls::button()
                        .test_id("locale-zh-cn-create")
                        .on_press(move || {
                            crate::i18n::apply_locale(crate::LanguageOption::ZhCn);
                        })
                        .child(text("set-zh-cn")),
                )
                .child(
                    crate::controls::button()
                        .test_id("locale-zh-tw-create")
                        .on_press(move || {
                            crate::i18n::apply_locale(crate::LanguageOption::ZhTw);
                        })
                        .child(text("set-zh-tw")),
                )
                .child(
                    crate::controls::button()
                        .test_id("locale-en-create")
                        .on_press(move || {
                            crate::i18n::apply_locale(crate::LanguageOption::En);
                        })
                        .child(text("set-en")),
                )
                .child(
                    crate::controls::button()
                        .test_id("locale-ru-create")
                        .on_press(move || {
                            crate::i18n::apply_locale(crate::LanguageOption::Ru);
                        })
                        .child(text("set-ru")),
                )
                .child(
                    crate::controls::button()
                        .test_id("check-create")
                        .on_press(move || {
                            let raw = format!("invalid input: Target already exists: {LONG_PATH}");
                            let formatted = crate::store::format_entry_error(false, &raw);
                            output.set(format!(
                                "{}|{}",
                                formatted.message,
                                formatted.detail.unwrap_or_default()
                            ));
                        })
                        .child(text("check-create")),
                )
                .child(
                    crate::controls::button()
                        .test_id("check-rename")
                        .on_press(move || {
                            let raw = format!("invalid input: Target already exists: {LONG_PATH}");
                            let formatted = crate::store::format_entry_error(true, &raw);
                            output.set(format!(
                                "{}|{}",
                                formatted.message,
                                formatted.detail.unwrap_or_default()
                            ));
                        })
                        .child(text("check-rename")),
                )
                .child(
                    crate::controls::button()
                        .test_id("check-win")
                        .on_press(move || {
                            let raw = format!("Target already exists: {WIN_PATH}");
                            let formatted = crate::store::format_entry_error(false, &raw);
                            output.set(format!(
                                "{}|{}",
                                formatted.message,
                                formatted.detail.unwrap_or_default()
                            ));
                        })
                        .child(text("check-win")),
                )
                .child(
                    crate::controls::button()
                        .test_id("check-other")
                        .on_press(move || {
                            let formatted =
                                crate::store::format_entry_error(false, "permission denied");
                            output.set(format!(
                                "{}|{}",
                                formatted.message,
                                formatted.detail.unwrap_or_default()
                            ));
                        })
                        .child(text("check-other")),
                )
        }

        let mut app = nsh_testing::Headless::start(nsh_engine::EngineConfig::new(
            nsh_testing::windowed_root::<Harness>(),
        ))
        .unwrap();
        app.wait_for("id:locale-zh-cn-create")?;
        for (btn, expect_create, expect_rename) in [
            (
                "id:locale-zh-cn-create",
                "创建失败：「Index.ets」已存在，请更换名称后重试。",
                "重命名失败：「Index.ets」已存在，请更换名称后重试。",
            ),
            (
                "id:locale-en-create",
                "Create failed: \"Index.ets\" already exists. Choose a different name and try again.",
                "Rename failed: \"Index.ets\" already exists. Choose a different name and try again.",
            ),
            (
                "id:locale-zh-tw-create",
                "建立失敗：「Index.ets」已存在，請更換名稱後重試。",
                "重新命名失敗：「Index.ets」已存在，請更換名稱後重試。",
            ),
            (
                "id:locale-ru-create",
                "Ошибка создания: «Index.ets» уже существует. Выберите другое имя и повторите попытку.",
                "Ошибка переименования: «Index.ets» уже существует. Выберите другое имя и повторите попытку.",
            ),
        ] {
            app.press(btn)?;
            app.press("id:check-create")?;
            app.wait_for(&format!("{expect_create}|{LONG_PATH}"))?;
            app.press("id:check-rename")?;
            app.wait_for(&format!("{expect_rename}|{LONG_PATH}"))?;
        }
        app.press("id:locale-en-create")?;
        app.press("id:check-win")?;
        app.wait_for(&format!(
            "Create failed: \"Index.ets\" already exists. Choose a different name and try again.|{WIN_PATH}"
        ))?;
        app.press("id:check-other")?;
        app.wait_for("Create failed: permission denied|")?;
        Ok(())
    }
}
