//! Filter Current Log, and custom views: create, edit, delete, import and export.

use super::files::file_type;
use crate::dialogs::FilterResult;
use crate::nav::NodeKind;
use crate::platform::{self};
use crate::table::Base;
use crate::window::Main;
use evtcore::filter::Filter;
use evtcore::views::CustomView;
use std::collections::HashSet;
use std::rc::Rc;

impl Main {
    /// Sources seen in the loaded events, for the filter dialog's picker.
    fn loaded_sources(&self) -> Vec<String> {
        let mut set: Vec<String> =
            self.table.events.borrow().iter().map(|e| e.provider.to_string()).collect::<HashSet<_>>().into_iter().collect();
        set.sort_by(|a, b| platform::compare_text(a, b));
        set
    }

    pub async fn filter_current(self: Rc<Self>) {
        let Some(cur) = self.current() else { return };
        let paths = cur.paths();
        let server = self.session().computer.clone();
        let base = cur.base.clone();
        let initial = cur.filter.clone();
        let r = self
            .dialogs
            .filter(
                tr!("filter.title"),
                tr!("button.apply"),
                &initial,
                cur.custom_xml.as_deref(),
                None,
                self.loaded_sources(),
                move |f, _| {
                    let resolve = |u: &str| evtcore::users::name_to_sid(server.as_deref(), u);
                    if f.is_empty()
                        && let Base::List(x) = &base
                    {
                        return Ok(x.clone());
                    }
                    f.query_list(&paths, &resolve)
                },
            )
            .await;
        match r.map(|r| r.0) {
            Some(FilterResult::Filter(f, _)) => self.set_filter(f, None),
            Some(FilterResult::Xml(x)) => self.set_filter(Filter::default(), Some(x)),
            None => {}
        }
    }

    pub fn clear_filter(&self) {
        if self.current().is_some_and(|c| c.is_filtered()) {
            self.set_filter(Filter::default(), None);
        }
    }

    pub async fn create_custom_view(self: Rc<Self>) {
        let cur = self.current();
        let logs =
            cur.as_ref().map(|c| c.paths().into_iter().filter(|p| !p.1).map(|p| p.0).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let initial = cur.as_ref().map(|c| c.filter.clone()).unwrap_or_default();
        let server = self.session().computer.clone();
        let r = self
            .dialogs
            .filter(
                tr!("view.create.title"),
                tr!("button.save"),
                &initial,
                None,
                Some((Some(("", "")), &logs)),
                self.loaded_sources(),
                move |f, logs| {
                    if logs.is_empty() {
                        return Err(tr!("filter.error.logs").into());
                    }
                    let paths: Vec<(String, bool)> = logs.iter().map(|l| (l.clone(), false)).collect();
                    let resolve = |u: &str| evtcore::users::name_to_sid(server.as_deref(), u);
                    f.query_list(&paths, &resolve)
                },
            )
            .await;
        let Some((result, meta)) = r else { return };
        let (name, description) = meta.unwrap_or_default();
        let (query, filter) = match result {
            FilterResult::Filter(f, logs) => {
                let paths: Vec<(String, bool)> = logs.iter().map(|l| (l.clone(), false)).collect();
                let server = self.session().computer.clone();
                let resolve = |u: &str| evtcore::users::name_to_sid(server.as_deref(), u);
                match f.query_list(&paths, &resolve) {
                    Ok(q) => (q, Some(f)),
                    Err(e) => return self.dialogs.message(tr!("view.create.title"), &e).await,
                }
            }
            FilterResult::Xml(x) => (x, None),
        };
        let mut view = CustomView { name, description, query, filter, ..Default::default() };
        match evtcore::views::save(&mut view) {
            Ok(path) => {
                self.build_tree();
                if let Some(n) = self.nav.find_key(&format!("view:{}", path.display())) {
                    self.select_node(&n, true);
                }
            }
            Err(e) => self.dialogs.message(tr!("view.error.save"), &e.to_string()).await,
        }
    }

    fn selected_view(&self) -> Option<Rc<CustomView>> {
        match self.nav.selected()?.kind.clone() {
            NodeKind::View(v) => Some(v),
            _ => None,
        }
    }

    pub async fn edit_view(self: Rc<Self>) {
        let Some(v) = self.selected_view() else { return };
        let logs = evtcore::filter::query_list_paths(&v.query).into_iter().filter(|p| !p.1).map(|p| p.0).collect::<Vec<_>>().join(", ");
        let server = self.session().computer.clone();
        let (initial, xml) = match &v.filter {
            Some(f) => (f.clone(), None),
            None => (Filter::default(), Some(v.query.as_str())),
        };
        let r = self
            .dialogs
            .filter(
                tr!("view.edit.title"),
                tr!("button.save"),
                &initial,
                xml,
                Some((Some((&v.name, &v.description)), &logs)),
                self.loaded_sources(),
                move |f, logs| {
                    let paths: Vec<(String, bool)> = logs.iter().map(|l| (l.clone(), false)).collect();
                    let resolve = |u: &str| evtcore::users::name_to_sid(server.as_deref(), u);
                    f.query_list(&paths, &resolve)
                },
            )
            .await;
        let mut view = (*v).clone();
        let Some((result, meta)) = r else { return };
        if let Some((name, description)) = meta {
            view.name = name;
            view.description = description;
        }
        match result {
            FilterResult::Filter(f, logs) => {
                let paths: Vec<(String, bool)> = logs.iter().map(|l| (l.clone(), false)).collect();
                let server = self.session().computer.clone();
                let resolve = |u: &str| evtcore::users::name_to_sid(server.as_deref(), u);
                match f.query_list(&paths, &resolve) {
                    Ok(q) => {
                        view.query = q;
                        view.filter = Some(f);
                    }
                    Err(e) => return self.dialogs.message(tr!("view.edit.title"), &e).await,
                }
            }
            FilterResult::Xml(x) => {
                view.query = x;
                view.filter = None;
            }
        }
        match evtcore::views::save(&mut view) {
            Ok(path) => {
                self.build_tree();
                if let Some(n) = self.nav.find_key(&format!("view:{}", path.display())) {
                    *self.nav.selected.borrow_mut() = None;
                    self.select_node(&n, true);
                }
            }
            Err(e) => {
                let msg =
                    if e.kind() == std::io::ErrorKind::PermissionDenied { tr!("view.error.shared").to_string() } else { e.to_string() };
                self.dialogs.message(tr!("view.error.save"), &msg).await
            }
        }
    }

    pub async fn delete_view(self: Rc<Self>) {
        let Some(v) = self.selected_view() else { return };
        if !self.dialogs.confirm(tr!("view.delete.title"), &tr!("view.delete.text", name = v.name), tr!("button.delete")).await {
            return;
        }
        if let Err(e) = evtcore::views::delete(&v) {
            return self.dialogs.message(tr!("view.error.delete"), &e.to_string()).await;
        }
        let parent = self.nav.selected().and_then(|n| n.parent());
        self.build_tree();
        if let Some(p) = parent.and_then(|p| self.nav.find_key(&p.key())) {
            self.select_node(&p, true);
        }
    }

    pub async fn export_view(self: Rc<Self>) {
        let Some(v) = self.selected_view() else { return };
        let Some(path) = self.pick(true, tr!("view.export.title"), vec![file_type("file.type.view", "*.xml")], "xml", &v.name).await else {
            return;
        };
        if let Err(e) = evtcore::views::export(&v, std::path::Path::new(&path)) {
            self.dialogs.message(tr!("view.error.export"), &e.to_string()).await;
        }
    }

    pub async fn import_view(self: Rc<Self>) {
        let Some(path) = self
            .pick(false, tr!("view.import.title"), vec![file_type("file.type.view", "*.xml"), file_type("file.type.all", "*.*")], "", "")
            .await
        else {
            return;
        };
        match evtcore::views::import(std::path::Path::new(&path)) {
            Some(v) => {
                self.build_tree();
                if let Some(n) = self.nav.find_key(&format!("view:{}", v.file.display())) {
                    self.select_node(&n, true);
                }
            }
            None => self.dialogs.message(tr!("view.import.title"), tr!("view.error.import")).await,
        }
    }
}
