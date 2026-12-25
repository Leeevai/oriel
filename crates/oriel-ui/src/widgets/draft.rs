//! Fields for what is kept in another form than it is typed in.

use super::{Editing, Field};
use crate::{Id, Ui};
use oriel_draw::Rect;
use std::hash::Hash;

/// What is being typed, for as long as the cursor is there.
pub(crate) struct Draft {
    text: String,
    /// Whether it means something.
    clear: bool,
    /// What is kept with this text. If it is something else, it was changed somewhere
    /// else, and this text is no longer about it.
    kept: String,
    /// What was kept before, until that has changed.
    before: Option<String>,
    /// What to keep while the text means nothing.
    good: String,
}

/// What a text means that somebody types.
pub(crate) struct Meaning {
    /// The same in the form in which it is kept.
    pub text: String,
    /// Whether it may well be the beginning of something else.
    pub early: bool,
}

impl Ui<'_> {
    /// A field for something that is kept in another form than it is typed in, such as a
    /// list. What is typed stays as it is until the cursor is gone or Enter is pressed.
    /// `read` says what it means, if anything. Returns what is to be kept from now on.
    pub(crate) fn draft(
        &mut self,
        id: impl Hash + Copy,
        area: Rect,
        kept: &str,
        field: Field,
        read: impl Fn(&str) -> Option<Meaning>,
    ) -> Option<String> {
        let draft = self.editing(id).and_then(|editing| editing.draft.take());
        let mut draft = draft.filter(|draft| {
            kept == draft.kept || draft.before.as_ref().is_some_and(|before| kept == before)
        });
        if let Some(draft) = &mut draft {
            draft.before.take_if(|_| kept == draft.kept);
        }
        let text = draft.as_ref().map_or(kept, |draft| &draft.text);
        let unclear = draft.as_ref().is_some_and(|draft| !draft.clear);
        let edited = self.field(id, area, text, Field { unclear, ..field });
        let mut next = None;
        if let Some(text) = edited.text {
            let good = draft.map_or_else(|| kept.to_owned(), |draft| draft.good);
            let meaning = read(&text);
            let clear = meaning.is_some();
            let (now, good) = match meaning {
                Some(Meaning { text, early: true }) => (text, good),
                Some(Meaning { text, .. }) => (text.clone(), text),
                None => (good.clone(), good),
            };
            next = (now != kept).then(|| now.clone());
            draft = Some(Draft {
                text,
                clear,
                before: next.is_some().then(|| kept.to_owned()),
                kept: now,
                good,
            });
        } else if edited.entered && !unclear {
            // From now on, it is shown as it is kept.
            draft = None;
            self.edit(id, kept);
        }
        if let Some(editing) = self.editing(id) {
            editing.draft = draft;
        }
        next
    }

    /// Whether somebody types something into a field that means nothing yet.
    pub(crate) fn is_unclear(&mut self, id: impl Hash) -> bool {
        let editing = self.editing(id);
        let draft = editing.and_then(|editing| editing.draft.as_ref());
        draft.is_some_and(|draft| !draft.clear)
    }

    /// A field, if it has the cursor.
    fn editing(&mut self, id: impl Hash) -> Option<&mut Editing> {
        let editing = self.memory.editing.as_mut();
        editing.filter(|editing| editing.id == Id::new(id))
    }
}
