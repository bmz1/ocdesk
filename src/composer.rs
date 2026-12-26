use crate::Workbench;
use rune::{Key, KeyEvent, TextEdit, Tx};
use session_view::composer::ComposerHost;
use std::collections::HashMap;

#[derive(Default)]
pub struct Drafts {
    key: (String, String),
    edit: TextEdit,
    saved: HashMap<(String, String), TextEdit>,
}
impl Drafts {
    pub fn select(&mut self, project: &str, session: &str) {
        if self.key.0 == project && self.key.1 == session {
            return;
        }
        self.edit.cancel_composition();
        self.edit.focused = false;
        let key = (project.to_owned(), session.to_owned());
        let next = self.saved.remove(&key).unwrap_or_default();
        let old = std::mem::replace(&mut self.edit, next);
        if !old.text.is_empty() {
            self.saved.insert(self.key.clone(), old);
        }
        self.key = key;
    }
    pub fn set_text(&mut self, value: &str) {
        let focused = self.edit.focused;
        self.edit = TextEdit::new(value);
        self.edit.focused = focused;
    }
    pub fn text(&self) -> &str {
        &self.edit.text
    }
}
impl ComposerHost for Workbench {
    fn composer_edit(&self) -> &TextEdit {
        &self.drafts.edit
    }
    fn composer_edit_mut(&mut self) -> &mut TextEdit {
        &mut self.drafts.edit
    }
    fn composer_has_extra_payload(&self) -> bool {
        !self.extras.staged_files.is_empty() || self.extras.pending_command.is_some()
    }
    fn composer_pick_attachment(&mut self, tx: &mut Tx) {
        tx.open_files(
            rune::FileDialogOptions::default(),
            |s: &mut Workbench, result: rune::FileDialogFilesResult, _| {
                if let Ok(Some(paths)) = result {
                    s.extras.stage_paths(paths);
                }
            },
        );
    }
    fn composer_before_editor(&self, p: &session_view::palette::Pal) -> Option<rune::El> {
        crate::ui::attachment_chips(self, p)
    }
    fn composer_on_change(&mut self, tx: &mut Tx) {
        tx.follow_edge();
        let text = self.drafts.edit.text.clone();
        if crate::composer_extras::active_slash_query(&text).is_some()
            && let Some(live) = &self.live
            && let Some(server) = live.server()
        {
            self.extras
                .ensure_catalog(server, live.directory(), live.wake());
        }
        let q = crate::composer_extras::active_mention_query(&text).map(str::to_owned);
        if let Some(query) = q
            && let Some(live) = &self.live
            && let Some(server) = live.server()
        {
            self.extras
                .search_files(server, live.directory(), &query, live.wake());
        } else {
            self.extras.mentions.clear();
            self.extras.mention_query.clear();
        }
    }
    fn composer_on_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.key == Key::Enter
            && self.prefs.send_on_cmd_enter
            && !ev.mods.cmd
            && !ev.mods.shift
            && !self.drafts.edit.is_composing()
        {
            self.drafts.edit.insert("\n");
            tx.follow_edge();
            return true;
        }
        false
    }
    fn composer_send(&mut self, tx: &mut Tx) {
        let edit = &mut self.drafts.edit;
        if edit.is_composing() {
            return;
        }
        let text = edit.text.to_string();
        let (mut command, files, skills) = self.extras.take_payload();
        let body = if let Some(cmd) = command.as_deref() {
            text.strip_prefix(&format!("/{cmd}"))
                .map(|rest| rest.trim_start().to_owned())
                .unwrap_or(text.clone())
        } else if let Some(rest) = text.strip_prefix('/')
            && let Some((name, tail)) = rest.split_once(char::is_whitespace)
            && self
                .extras
                .slash_items
                .iter()
                .any(|s| !s.is_skill && s.name == name)
        {
            command = Some(name.to_owned());
            tail.trim_start().to_owned()
        } else {
            text
        };
        if let Some(live) = &mut self.live
            && live.send_rich(body, command, files, skills)
        {
            let focused = edit.focused;
            *edit = TextEdit::new("");
            edit.focused = focused;
            self.extras.mentions.clear();
            self.extras.mention_query.clear();
            tx.instant();
        }
    }
    fn composer_stop(&mut self, tx: &mut Tx) {
        if let Some(live) = &mut self.live {
            live.stop();
            tx.instant();
        }
    }
    fn composer_toolbar_items(
        &self,
        p: &session_view::palette::Pal,
        _scope: &str,
        _queues: bool,
    ) -> Vec<rune::El> {
        let mut items = vec![session_view::composer::attach_button::<Self>(p)];
        if let Some(live) = &self.live
            && live.turn().is_some()
        {
            items.push(crate::ui::model_picker_chip(live, p));
            items.push(crate::ui::agent_picker_chip(self, live, p));
        }
        items.push(rune::spacer().key("room").h(28.0).min_w(0.0));
        items
    }
}
