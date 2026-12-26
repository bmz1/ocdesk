use crate::Workbench;
use rune::{TextEdit, Tx};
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
}
impl ComposerHost for Workbench {
    fn composer_edit(&self) -> &TextEdit {
        &self.drafts.edit
    }
    fn composer_edit_mut(&mut self) -> &mut TextEdit {
        &mut self.drafts.edit
    }
    fn composer_send(&mut self, tx: &mut Tx) {
        let edit = &mut self.drafts.edit;
        if edit.is_composing() {
            return;
        }
        if let Some(live) = &mut self.live
            && live.send(edit.text.to_string())
        {
            let focused = edit.focused;
            *edit = TextEdit::new("");
            edit.focused = focused;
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
        }
        items.push(rune::spacer().key("room").h(28.0).min_w(0.0));
        items
    }
}
