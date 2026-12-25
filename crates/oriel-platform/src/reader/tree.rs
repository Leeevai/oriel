//! What a screen reader finds, in the words of AccessKit, and what it wants in ours.

use accesskit::{
    Action, ActionData, ActionRequest, Affine, HasPopup, Live, Node, NodeId, Rect, Role,
    TextDirection, TextPosition, TextSelection, Toggled, TreeId, TreeInfo, TreeUpdate, Vec2,
};
use oriel_draw::Point;
use oriel_ui::{
    Event, Id,
    spoken::{Kind, Part, Spoken, Wish},
};
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;

/// The window, which everything is in.
const ROOT: NodeId = NodeId(0);
/// The most characters in a run of text. Places in it have to fit into a byte.
const RUN: usize = 200;

/// What was read out, and where the window was then.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Page {
    pub spoken: Spoken,
    /// The top left of the window, in logical units from that of the display.
    pub from: Point,
    pub scale: f32,
}

impl Page {
    /// All of it for AccessKit, which finds out what is new.
    pub fn tree(&self) -> TreeUpdate {
        let mut root = Node::new(if cfg!(windows) {
            Role::Window
        } else {
            // The window itself is there already.
            Role::GenericContainer
        });
        root.set_label("Oriel");
        // Places are in pixels, from the top left of the window.
        let from = Vec2::new(-f64::from(self.from.x), -f64::from(self.from.y));
        root.set_transform(Affine::scale(self.scale.into()) * Affine::translate(from));
        let focus = self.spoken.rests_on();
        let mut children: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        let mut nodes = Vec::with_capacity(self.spoken.parts.len() + 1);
        for part in &self.spoken.parts {
            let id = number(part.id);
            let within = part.within.map_or(ROOT, number);
            children.entry(within).or_default().push(id);
            let mut node = node(part);
            if focus == Some(part.id) {
                node.add_action(Action::Focus);
            }
            if let Kind::Field { .. } = part.kind {
                let runs = runs(part);
                node.set_children(runs.iter().map(|run| run.id).collect::<Vec<_>>());
                if let Some((anchor, focus)) = part.selected {
                    node.set_text_selection(TextSelection {
                        anchor: position(&runs, anchor),
                        focus: position(&runs, focus),
                    });
                }
                nodes.extend(runs.into_iter().map(|run| (run.id, run.node)));
            }
            nodes.push((id, node));
        }
        nodes.push((ROOT, root));
        for (id, node) in &mut nodes {
            if let Some(children) = children.remove(id) {
                node.set_children(children);
            }
        }
        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: focus.map_or(ROOT, number),
        }
    }

    /// What a screen reader asks for.
    pub fn wish(&self, request: ActionRequest) -> Option<Event> {
        let id = Id::from_number(request.target_node.0);
        let wish = match (request.action, request.data) {
            (Action::Click, _) => Wish::Press,
            (Action::Focus, _) => Wish::Focus,
            (Action::ScrollIntoView, _) => Wish::Show,
            (Action::ShowContextMenu, _) => Wish::Actions,
            (Action::Increment, _) => Wish::Step(1.0),
            (Action::Decrement, _) => Wish::Step(-1.0),
            (Action::SetValue, Some(ActionData::NumericValue(to))) => Wish::Set(to as f32),
            (Action::SetValue, Some(ActionData::Value(text))) => Wish::Write(text.into()),
            (Action::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
                let part = self.spoken.parts.iter().find(|part| part.id == id)?;
                let runs = runs(part);
                let from = bytes(&runs, selection.anchor)?;
                Wish::Select(from, bytes(&runs, selection.focus)?)
            }
            _ => return None,
        };
        Some(Event::Wished(id, wish))
    }
}

fn number(id: Id) -> NodeId {
    NodeId(id.number())
}

fn role(kind: Kind) -> Role {
    match kind {
        Kind::Group => Role::Group,
        Kind::Tabs => Role::TabList,
        Kind::Tab => Role::Tab,
        // On a Mac, options are nothing but text, which does not sound as if it could be
        // pressed.
        Kind::Row if cfg!(target_os = "macos") => Role::Button,
        Kind::Row => Role::ListBoxOption,
        Kind::Text => Role::Label,
        // The adapter for the Mac has a name for headings that VoiceOver does not know.
        // It has the right one for these.
        Kind::Heading if cfg!(target_os = "macos") => Role::DocSubtitle,
        Kind::Heading => Role::Heading,
        Kind::Button | Kind::Keys => Role::Button,
        Kind::Switch => Role::Switch,
        Kind::Box => Role::CheckBox,
        Kind::Slider => Role::Slider,
        Kind::Choices => Role::RadioGroup,
        Kind::Choice => Role::RadioButton,
        Kind::Opener => Role::ComboBox,
        Kind::Field { lines: true, .. } => Role::MultilineTextInput,
        Kind::Field { .. } => Role::TextInput,
        Kind::Menu => Role::Menu,
        Kind::Entry => Role::MenuItem,
        Kind::News => Role::Status,
    }
}

/// All there is to say about something, but not what it is in or what is in it.
fn node(part: &Part) -> Node {
    let mut node = Node::new(role(part.kind));
    let area = part.area;
    node.set_bounds(Rect::new(
        area.x.into(),
        area.y.into(),
        area.right().into(),
        area.bottom().into(),
    ));
    let mut more = part.more.clone();
    match part.kind {
        Kind::Text => node.set_value(part.name.as_str()),
        // Buttons have no value.
        Kind::Keys => node.set_label(format!("{}: {}", part.name, part.value)),
        _ => {
            node.set_label(part.name.as_str());
            if !part.value.is_empty() {
                node.set_value(part.value.as_str());
            }
        }
    }
    match (part.kind, part.on) {
        (Kind::Row, Some(on)) if cfg!(target_os = "macos") => {
            if on {
                more = [more.as_str(), "chosen"].join(if more.is_empty() { "" } else { ", " });
            }
        }
        (Kind::Row | Kind::Tab, Some(on)) => node.set_selected(on),
        (Kind::Entry, Some(on)) => {
            node.set_role(Role::MenuItemRadio);
            node.set_toggled(Toggled::from(on));
        }
        (_, Some(on)) => node.set_toggled(Toggled::from(on)),
        (_, None) => {}
    }
    if !more.is_empty() {
        node.set_description(more);
    }
    if let Some(number) = part.number {
        node.set_numeric_value(number.now.into());
        node.set_min_numeric_value(number.least.into());
        node.set_max_numeric_value(number.most.into());
        node.set_numeric_value_step(number.step.into());
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
        node.add_action(Action::SetValue);
    }
    match part.kind {
        Kind::Heading => node.set_level(2),
        Kind::News => node.set_live(Live::Polite),
        Kind::Opener => node.set_has_popup(HasPopup::Listbox),
        Kind::Field { fixed, .. } => {
            node.add_action(Action::SetTextSelection);
            if fixed {
                node.set_read_only();
            } else {
                node.add_action(Action::SetValue);
            }
        }
        _ => {}
    }
    let still = matches!(
        part.kind,
        Kind::Group
            | Kind::Tabs
            | Kind::Text
            | Kind::Heading
            | Kind::Choices
            | Kind::Menu
            | Kind::News
    );
    if !still {
        node.add_action(Action::ScrollIntoView);
        if part.keys {
            node.add_action(Action::Focus);
        }
        if !matches!(part.kind, Kind::Slider | Kind::Field { .. }) {
            node.add_action(Action::Click);
        }
    }
    if part.actions {
        node.add_action(Action::ShowContextMenu);
    }
    node
}

/// A piece of the text in a field.
struct Run {
    id: NodeId,
    node: Node,
    /// Where it begins, in bytes.
    start: usize,
    /// How many bytes each of its characters takes.
    lengths: Vec<u8>,
}

/// The text in a field, line by line.
fn runs(part: &Part) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut start = 0;
    let mut lines: Vec<&str> = part.value.split_inclusive('\n').collect();
    if part.value.is_empty() || part.value.ends_with('\n') {
        lines.push("");
    }
    for line in lines {
        let from = runs.len();
        let characters: Vec<&str> = line.graphemes(true).flat_map(small).collect();
        // An empty line is a run too.
        let mut pieces: Vec<&[&str]> = characters.chunks(RUN).collect();
        if pieces.is_empty() {
            pieces.push(&[]);
        }
        for piece in pieces {
            let text = piece.concat();
            let mut node = Node::new(Role::TextRun);
            let lengths: Vec<u8> = piece.iter().map(|one| one.len() as u8).collect();
            node.set_character_lengths(lengths.as_slice());
            node.set_word_starts(words(piece));
            node.set_text_direction(TextDirection::LeftToRight);
            let id = number(part.id.part(("run", runs.len())));
            let long = text.len();
            node.set_value(text);
            runs.push(Run {
                id,
                node,
                start,
                lengths,
            });
            start += long;
        }
        for index in from + 1..runs.len() {
            let (before, id) = (runs[index - 1].id, runs[index].id);
            runs[index - 1].node.set_next_on_line(id);
            runs[index].node.set_previous_on_line(before);
        }
    }
    runs
}

/// A character, or what it is made of if it takes too many bytes.
fn small(character: &str) -> impl Iterator<Item = &str> {
    let is_long = character.len() > 255;
    character.split_inclusive(move |_| is_long)
}

/// Which characters begin a word.
fn words(piece: &[&str]) -> Vec<u8> {
    let blank = |index: usize| piece[index].chars().all(char::is_whitespace);
    let begins = |index: &usize| *index > 0 && !blank(*index) && blank(index - 1);
    (0..piece.len()).filter(begins).map(|at| at as u8).collect()
}

/// The place of a byte in a text.
fn position(runs: &[Run], byte: usize) -> TextPosition {
    let run = runs.iter().rev().find(|run| run.start <= byte);
    let run = run.unwrap_or(&runs[0]);
    let mut left = byte - run.start;
    let before = run.lengths.iter().take_while(|length| {
        let length = usize::from(**length);
        let fits = length <= left;
        left -= if fits { length } else { 0 };
        fits
    });
    TextPosition {
        node: run.id,
        character_index: before.count(),
    }
}

/// The byte at a place in a text.
fn bytes(runs: &[Run], at: TextPosition) -> Option<usize> {
    let run = runs.iter().find(|run| run.id == at.node)?;
    let before = run.lengths.iter().take(at.character_index);
    Some(run.start + before.map(|length| usize::from(*length)).sum::<usize>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit_consumer::{NodeRef, Tree};
    use oriel_ui::spoken::Number;

    fn part(id: u64, kind: Kind, name: &str) -> Part {
        Part {
            id: Id::from_number(id),
            kind,
            name: name.into(),
            keys: true,
            area: oriel_draw::Rect::new(110.0, 20.0, 40.0, 10.0),
            ..Part::default()
        }
    }

    fn field(value: &str, selected: (usize, usize)) -> Page {
        let kind = Kind::Field {
            lines: true,
            fixed: false,
        };
        let field = Part {
            value: value.into(),
            selected: Some(selected),
            ..part(1, kind, "Note")
        };
        page(vec![field])
    }

    fn page(parts: Vec<Part>) -> Page {
        let focus = parts.last().map(|part| part.id);
        Page {
            spoken: Spoken { parts, focus },
            from: Point::new(100.0, 0.0),
            scale: 2.0,
        }
    }

    fn within(id: u64, part: Part) -> Part {
        Part {
            within: Some(Id::from_number(id)),
            ..part
        }
    }

    fn request(id: u64, action: Action, data: Option<ActionData>) -> ActionRequest {
        ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(id),
            data,
        }
    }

    fn children(node: &NodeRef) -> Vec<u64> {
        node.children().map(|child| child.locate().0.0).collect()
    }

    #[test]
    fn everything_is_where_it_belongs() {
        let page = page(vec![
            part(1, Kind::Tabs, "Pages"),
            within(1, part(2, Kind::Tab, "Home")),
            within(1, part(3, Kind::Tab, "Timers")),
            part(4, Kind::Text, "Nothing plays"),
            part(5, Kind::Button, "Play"),
        ]);
        let tree = Tree::new(page.tree(), true);
        let root = tree.state().root();
        assert_eq!(children(&root), [1, 4, 5]);
        assert_eq!(children(&root.children().next().unwrap()), [2, 3]);
        let play = tree.state().focus().unwrap();
        assert_eq!(play.label().as_deref(), Some("Play"));
        // In pixels, from the corner of the window.
        let area = play.bounding_box().unwrap();
        assert_eq!((area.x0, area.y0), (20.0, 40.0));
        assert_eq!((area.x1, area.y1), (100.0, 60.0));
    }

    #[test]
    fn what_is_asked_for_is_a_wish() {
        let number = Number {
            now: 2.0,
            least: 0.0,
            most: 10.0,
            step: 1.0,
        };
        let page = page(vec![Part {
            number: Some(number),
            ..part(7, Kind::Slider, "Size")
        }]);
        let wish = |action, data| page.wish(request(7, action, data));
        let wished = |wish| Some(Event::Wished(Id::from_number(7), wish));
        assert_eq!(wish(Action::Click, None), wished(Wish::Press));
        assert_eq!(wish(Action::Decrement, None), wished(Wish::Step(-1.0)));
        let five = ActionData::NumericValue(5.0);
        assert_eq!(wish(Action::SetValue, Some(five)), wished(Wish::Set(5.0)));
        let text = ActionData::Value("five".into());
        let write = wished(Wish::Write("five".into()));
        assert_eq!(wish(Action::SetValue, Some(text)), write);
        assert_eq!(wish(Action::ScrollUp, None), None);
    }

    #[test]
    fn text_is_the_same_on_both_sides() {
        let long = "é".repeat(450);
        let marks = format!("a{} b", "\u{301}".repeat(200));
        for text in ["", "one", "one two\nthree\n", "ça va 👩‍👩‍👧 so", &long, &marks] {
            let tree = Tree::new(field(text, (0, 0)).tree(), true);
            let state = tree.state();
            let node = state.focus().unwrap();
            assert_eq!(node.document_range().text(), text);
        }
    }

    #[test]
    fn a_selection_is_the_same_on_both_sides() {
        let text = "ça va\nbien 👩‍👩‍👧 so";
        let from = text.find("va").unwrap();
        let to = text.find(" so").unwrap();
        let page = field(text, (from, to));
        let tree = Tree::new(page.tree(), true);
        let node = tree.state().focus().unwrap();
        let selected = node.text_selection().unwrap();
        assert_eq!(selected.text(), &text[from..to]);
        let update = page.tree();
        let (_, node) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == NodeId(1))
            .unwrap();
        let selection = *node.text_selection().unwrap();
        let data = ActionData::SetTextSelection(selection);
        let wish = page.wish(request(1, Action::SetTextSelection, Some(data)));
        let select = Event::Wished(Id::from_number(1), Wish::Select(from, to));
        assert_eq!(wish, Some(select));
    }

    #[test]
    fn words_begin_after_blanks() {
        let piece: Vec<&str> = " one  two, x\n".graphemes(true).collect();
        assert_eq!(words(&piece), [1, 6, 11]);
        assert!(words(&[]).is_empty());
    }
}
