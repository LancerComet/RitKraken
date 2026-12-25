mod commands;

use std::rc::Rc;

use gpui_kit::{component::tooltip::Tooltip, prelude::*, *};
use ritkraken_git::{RefKind, RefOperation, RefRequest, Reference};

use crate::{
    app::{
        Client, RepoOperation,
        compare::CompareRef,
        widgets::{
            delete_dialog::DeleteDialog,
            menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem, menu_style},
        },
    },
    i18n::tr,
};

type OpenChange = Rc<dyn Fn(bool, &mut Window, &mut App)>;

fn delete_label(reference: &Reference) -> String {
    tr!("app.ref_menu.delete", name = &reference.name)
}

#[derive(Clone)]
pub(in crate::app) struct RefMenu {
    id: u64,
    owner: WeakEntity<Client>,
    on_open_change: Option<OpenChange>,
}

impl RefMenu {
    pub fn new(id: u64, owner: WeakEntity<Client>) -> Self {
        Self {
            id,
            owner,
            on_open_change: None,
        }
    }

    pub fn on_open_change(
        mut self,
        callback: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(callback));
        self
    }

    pub fn target(
        &self,
        element: Stateful<Div>,
        reference: Option<&Reference>,
        related_remotes: &[Reference],
    ) -> AnyElement {
        let Some(reference) = reference else {
            return element.into_any_element();
        };
        let menu = self.clone();
        let reference = reference.clone();
        let related_remotes = related_remotes.to_vec();
        element
            .context_menu(move |popup, window, cx| {
                menu.build(popup, &reference, &related_remotes, window, cx)
            })
            .into_any_element()
    }

    /// Context menu for a remote's sidebar group node.
    pub fn remote_target(&self, element: Stateful<Div>, remote: &str) -> AnyElement {
        let menu = self.clone();
        let remote = remote.to_owned();
        element
            .context_menu(move |popup, window, cx| menu.build_remote(popup, &remote, window, cx))
            .into_any_element()
    }

    fn build_remote(
        &self,
        menu: PopupMenu,
        remote: &str,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        if let Some(callback) = &self.on_open_change {
            callback(true, window, cx);
            let callback = callback.clone();
            cx.subscribe_in(
                &cx.entity(),
                window,
                move |_, _, _: &DismissEvent, window, cx| {
                    callback(false, window, cx);
                },
            )
            .detach();
        }
        let menu = menu_style(menu, window).min_w(px(220.)).max_w(px(540.));
        self.remote_items(menu, remote, cx)
    }

    fn remote_items(
        &self,
        mut menu: PopupMenu,
        remote: &str,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(owner) = self.owner.upgrade() else {
            return menu;
        };
        let Some(tab) = owner.read(cx).tab(self.id) else {
            return menu;
        };
        let snapshot = &tab.history.data.snapshot;
        let reason = if tab.busy {
            Some(tr!("app.commit_menu.busy"))
        } else if snapshot.sequence.is_some() {
            Some(tr!("app.commit_menu.in_progress"))
        } else if tab.rebase.is_some() {
            Some(tr!("app.rebase.planning_active"))
        } else {
            None
        };
        menu = menu.label(tr!("app.remotes.label", name = remote));
        let id = self.id;
        let name = remote.to_owned();
        menu = menu.item(self.action_item(
            tr!("app.toolbar.fetch_remote", remote = remote),
            reason.clone(),
            move |client, window, cx| {
                client.update_repo(id, Some(RepoOperation::Fetch(Some(name.clone()))), window, cx);
            },
        ));
        let name = remote.to_owned();
        menu = menu.item(self.action_item(
            tr!("app.remotes.edit"),
            reason.clone(),
            move |client, window, cx| client.open_edit_remote(id, &name, window, cx),
        ));
        let name = remote.to_owned();
        menu = menu.item(self.action_item(
            tr!("app.remotes.delete", name = remote),
            reason,
            move |_, window, cx| {
                DeleteDialog::open(
                    id,
                    tr!("app.remotes.delete_title"),
                    tr!("app.remotes.confirm_delete", name = &name),
                    RepoOperation::RemoveRemote(name.clone()),
                    window,
                    cx,
                );
            },
        ));
        let name = remote.to_owned();
        menu.separator().item(
            PopupMenuItem::new(tr!("app.ref_menu.copy_name")).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(name.clone()));
            }),
        )
    }

    fn build(
        &self,
        menu: PopupMenu,
        reference: &Reference,
        related_remotes: &[Reference],
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        if let Some(callback) = &self.on_open_change {
            callback(true, window, cx);
            let callback = callback.clone();
            cx.subscribe_in(
                &cx.entity(),
                window,
                move |_, _, _: &DismissEvent, window, cx| {
                    callback(false, window, cx);
                },
            )
            .detach();
        }
        let menu = menu_style(menu, window).min_w(px(220.)).max_w(px(540.));
        let mut menu = self.items(menu, reference, window, cx);
        for reference in related_remotes.iter().cloned() {
            let source = self.clone();
            menu = menu.submenu(
                reference.name.clone(),
                window,
                cx,
                move |menu, window, cx| {
                    source.items(menu_style(menu, window), &reference, window, cx)
                },
            );
        }
        menu
    }

    fn items(
        &self,
        mut menu: PopupMenu,
        reference: &Reference,
        _: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(owner) = self.owner.upgrade() else {
            return menu;
        };
        let Some(tab) = owner.read(cx).tab(self.id) else {
            return menu;
        };
        let snapshot = &tab.history.data.snapshot;
        let current = snapshot.is_current_branch(reference);
        let other_worktree = reference.kind == RefKind::Local && reference.checked_out && !current;
        let reason = if tab.busy {
            Some(tr!("app.commit_menu.busy"))
        } else if snapshot.sequence.is_some() {
            Some(tr!("app.commit_menu.in_progress"))
        } else if tab.rebase.is_some() {
            Some(tr!("app.rebase.planning_active"))
        } else if other_worktree {
            Some(tr!("app.ref_menu.in_use"))
        } else {
            None
        };
        let kind_label = match reference.kind {
            RefKind::Local => "app.ref_menu.local",
            RefKind::Remote => "app.ref_menu.remote",
            RefKind::Tag => "app.ref_menu.tag",
        };
        menu = menu.label(tr!(kind_label, name = &reference.name));
        let request = |operation| RefRequest::new(snapshot, reference.clone(), operation);
        if current {
            menu = menu.item(
                PopupMenuItem::new(tr!("app.ref_menu.current"))
                    .checked(true)
                    .disabled(true),
            );
        } else {
            let label = match reference.kind {
                RefKind::Remote => "app.ref_menu.track",
                RefKind::Local => "app.ref_menu.checkout",
                RefKind::Tag => "app.ref_menu.checkout_tag",
            };
            menu = menu.item(self.operation_item(
                tr!(label),
                RefRequest::checkout(snapshot, reference.clone()),
                reason.clone(),
            ));
        }
        if reference.kind != RefKind::Remote {
            menu = menu.item(self.operation_item(
                tr!("app.ref_menu.rename"),
                request(RefOperation::Rename(reference.name.clone())),
                reason.clone(),
            ));
        }
        if reference.kind == RefKind::Tag {
            for remote in &snapshot.remotes {
                menu = menu.item(self.operation_item(
                    tr!(
                        "app.ref_menu.push_tag",
                        name = &reference.name,
                        remote = remote
                    ),
                    request(RefOperation::PushTag(remote.clone())),
                    reason.clone(),
                ));
            }
        }
        let delete_reason = if current {
            Some(tr!("app.ref_menu.in_use"))
        } else {
            reason.clone()
        };
        menu = menu.item(self.operation_item(
            delete_label(reference),
            request(RefOperation::Delete),
            delete_reason,
        ));
        if reference.kind == RefKind::Tag {
            for remote in &snapshot.remotes {
                menu = menu.item(self.operation_item(
                    tr!(
                        "app.ref_menu.delete_remote_tag",
                        name = &reference.name,
                        remote = remote
                    ),
                    request(RefOperation::DeleteRemoteTag(remote.clone())),
                    reason.clone(),
                ));
            }
        }
        if !current {
            let head = CompareRef::head(snapshot);
            let compare = CompareRef::reference(reference);
            let id = self.id;
            menu = menu.item(self.action_item(
                tr!("app.compare.menu_entry"),
                None,
                move |client, window, cx| {
                    client.open_compare(id, head.clone(), compare.clone(), window, cx);
                },
            ));
        }
        let full = reference.full_name();
        let hidden_ref = tab.history.filter.hidden.contains(&full);
        let soloed = tab.history.filter.solo.contains(&full);
        let filter_reason = if tab.busy {
            Some(tr!("app.commit_menu.busy"))
        } else if tab.rebase.is_some() {
            Some(tr!("app.rebase.planning_active"))
        } else {
            None
        };
        let hide_reason = if hidden_ref {
            filter_reason.clone()
        } else if current {
            Some(tr!("app.ref_menu.always_shown"))
        } else {
            filter_reason.clone()
        };
        let label = if hidden_ref {
            "app.ref_menu.show_in_graph"
        } else {
            "app.ref_menu.hide_in_graph"
        };
        let id = self.id;
        let name = full.clone();
        menu = menu.separator().item(self.action_item(
            tr!(label),
            hide_reason,
            move |client, window, cx| client.toggle_graph_hidden(id, name.clone(), window, cx),
        ));
        let label = if soloed {
            "app.ref_menu.remove_solo"
        } else {
            "app.ref_menu.solo_in_graph"
        };
        let id = self.id;
        menu = menu.item(
            self.action_item(tr!(label), filter_reason, move |client, window, cx| {
                client.toggle_graph_solo(id, full.clone(), window, cx)
            }),
        );
        let name = reference.name.clone();
        let hash = reference.id.clone();
        menu.separator()
            .item(
                PopupMenuItem::new(tr!("app.ref_menu.copy_name")).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(name.clone()));
                }),
            )
            .item(
                PopupMenuItem::new(tr!("app.commit_menu.copy_hash")).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()));
                }),
            )
    }

    fn operation_item(
        &self,
        label: String,
        request: RefRequest,
        reason: Option<String>,
    ) -> PopupMenuItem {
        let id = self.id;
        self.action_item(label, reason, move |client, window, cx| {
            client.run_ref_action(id, request.clone(), window, cx)
        })
    }

    fn action_item(
        &self,
        label: String,
        reason: Option<String>,
        action: impl Fn(&mut Client, &mut Window, &mut Context<Client>) + 'static,
    ) -> PopupMenuItem {
        let source = self.clone();
        let disabled = reason.is_some();
        PopupMenuItem::element(move |_, _| {
            div()
                .id(SharedString::from(format!("reference-menu-{label}")))
                .w_full()
                .child(label.clone())
                .when_some(reason.clone(), |item, reason| {
                    item.tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
                })
        })
        .disabled(disabled)
        .on_click(move |_, window, cx| {
            let _ = source
                .owner
                .update(cx, |client, cx| action(client, window, cx));
        })
    }
}
