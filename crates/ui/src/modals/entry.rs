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
    let error_dismissed = signal(false);
    nsh_core::element::on_key_with(
        "escape",
        nsh_core::element::KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| {
            if error().is_some() && !error_dismissed.get_untracked() {
                error_dismissed.set(true);
                nsh_core::element::after_render(move || input.focus());
                return;
            }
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
                    error_dismissed.set(false);
                    edit(value.to_owned());
                })
                .on_submit(move |_: &str| {
                    closed.set(true);
                    error_dismissed.set(false);
                    commit();
                    if error().is_some() {
                        closed.set(false)
                    }
                }),
        )
        .child(when(
            move || error().is_some() && !error_dismissed.get(),
            move || {
                text(move || error().unwrap_or_default())
                    .text_size(px(12.))
                    .text_color(|| theme().destructive)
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
    fn escape_dismisses_entry_error_before_cancelling_draft() -> Result<(), String> {
        use nsh_core::prelude::*;
        use std::time::Duration;

        #[component]
        fn Harness() -> impl IntoElement {
            crate::theme::apply_ide_theme();
            crate::i18n::init_i18n(crate::LanguageOption::En);
            crate::projects::test_scope();
            view()
                .size_full()
                .flex_col()
                .child(
                    crate::controls::button()
                        .test_id("open-new-entry")
                        .on_press(|| {
                            crate::store::begin_new_entry(String::new(), false);
                        })
                        .child(text("open")),
                )
                .child(when(
                    || crate::store::creation_parent().is_some(),
                    || super::field(0, false),
                ))
        }

        let mut app = nsh_testing::Headless::start(nsh_engine::EngineConfig::new(
            nsh_testing::windowed_root::<Harness>(),
        ))
        .unwrap();
        let timeout = Duration::from_secs(1);

        app.wait_for("id:open-new-entry")?;
        app.press("id:open-new-entry")?;
        app.wait_for("id:tree-edit")?;
        app.type_text("id:tree-edit", "bad/name")?;
        app.wait_for("Names cannot contain path separators")?;

        // First Escape hides the error while preserving the input and draft.
        app.press_key("escape")?;
        app.wait_for_gone("Names cannot contain path separators", timeout)?;
        assert_eq!(app.screen().input_text("id:tree-edit")?, Some("bad/name"));

        // Second Escape cancels and closes the inline editor.
        app.press_key("escape")?;
        app.wait_for_gone("id:tree-edit", timeout)?;
        Ok(())
    }
}
