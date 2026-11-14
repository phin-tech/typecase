//! A font picker: the font families installed, each named in its own face, with a search box to
//! find one by name. The app can put choices of its own at the top, such as "the app's font",
//! which follow the theme rather than naming a family.
//!
//! It's gpui-kit's searchable `Select`. The app keeps the choice, hearing of it through
//! [`FontPickerEvent::Chose`], and calls [`FontPicker::show`] when it changes from elsewhere.

use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{IndexPath, Sizable as _};
use gpui_kit::*;

/// A font as chosen: one of the app's own choices, by its key, or an installed family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Font {
    Preset(SharedString),
    Family(SharedString),
}

/// One of the app's own choices, listed above the installed families.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Preset {
    /// What the app knows it by, given back in [`Font::Preset`].
    pub key: SharedString,
    /// What the list calls it, such as "The app's font".
    pub label: SharedString,
    /// The family it's drawn in, in the list and on the button.
    pub face: SharedString,
}

impl Preset {
    /// The choice the app knows as `key`, listed as `label` and drawn in `face`.
    pub fn new(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        face: impl Into<SharedString>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            face: face.into(),
        }
    }
}

/// A line in the list: its name, drawn in the face it names.
#[derive(Debug, Clone)]
pub struct FontLine {
    label: SharedString,
    face: SharedString,
    font: Font,
}

impl SearchableListItem for FontLine {
    type Value = Font;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(
            div()
                .font_family(self.face.clone())
                .child(self.label.clone())
                .into_any_element(),
        )
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .font_family(self.face.clone())
            .child(self.label.clone())
    }

    fn value(&self) -> &Font {
        &self.font
    }
}

/// The families installed, sorted and once each, leaving out the system's hidden ones (their
/// names start with a dot).
pub fn families(cx: &App) -> Vec<SharedString> {
    let mut names: Vec<String> = cx
        .text_system()
        .all_font_names()
        .into_iter()
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names.into_iter().map(SharedString::from).collect()
}

/// The lines of the list: `presets`, then `families`.
pub fn lines(presets: &[Preset], families: &[SharedString]) -> Vec<FontLine> {
    presets
        .iter()
        .map(|preset| FontLine {
            label: preset.label.clone(),
            face: preset.face.clone(),
            font: Font::Preset(preset.key.clone()),
        })
        .chain(families.iter().map(|family| FontLine {
            label: family.clone(),
            face: family.clone(),
            font: Font::Family(family.clone()),
        }))
        .collect()
}

/// What the picker says when a font is chosen from it.
#[derive(Debug, Clone)]
pub enum FontPickerEvent {
    Chose(Font),
}

/// A pop-up button naming the font chosen, in that font, opening the searchable list.
pub struct FontPicker {
    select: Entity<SelectState<SearchableVec<FontLine>>>,
    _chose: Subscription,
}

impl EventEmitter<FontPickerEvent> for FontPicker {}

impl FontPicker {
    /// Lists `presets` above the installed families, with `chosen` on the button. A family that
    /// isn't installed any more is still listed, so the button can name it.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "public; taking a reference would break the apps"
    )]
    pub fn new(
        presets: Vec<Preset>,
        chosen: Option<Font>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut families = families(cx);
        if let Some(Font::Family(family)) = &chosen
            && !families.contains(family)
        {
            families.insert(0, family.clone());
        }
        let lines = lines(&presets, &families);
        let at = chosen
            .as_ref()
            .and_then(|chosen| lines.iter().position(|line| &line.font == chosen))
            .map(|row| IndexPath::default().row(row));
        // A searchable list, so typing in the box narrows it to the families whose names have it.
        let lines = SearchableVec::new(lines);
        let select = cx.new(|cx| SelectState::new(lines, at, window, cx).searchable(true));
        let chose = cx.subscribe(
            &select,
            |_, _, event: &SelectEvent<SearchableVec<FontLine>>, cx| {
                let SelectEvent::Confirm(Some(font)) = event else {
                    return;
                };
                cx.emit(FontPickerEvent::Chose(font.clone()));
            },
        );
        Self {
            select,
            _chose: chose,
        }
    }

    /// Shows `font` on the button, as when it's put back to its default.
    pub fn show(&mut self, font: &Font, window: &mut Window, cx: &mut Context<Self>) {
        self.select
            .update(cx, |select, cx| select.set_selected_value(font, window, cx));
    }
}

impl Render for FontPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(rems(14.)).child(
            Select::new(&self.select)
                .small()
                .menu_max_h(rems(360. / 13.))
                .search_placeholder("Find a font"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Font, Preset, lines};
    use gpui_kit::SharedString;

    #[test]
    fn the_apps_own_choices_come_before_the_families() {
        let presets = [Preset {
            key: "app".into(),
            label: "The app's font".into(),
            face: "Inter".into(),
        }];
        let families: Vec<SharedString> = vec!["Georgia".into(), "Iosevka".into()];
        let fonts: Vec<Font> = lines(&presets, &families)
            .into_iter()
            .map(|line| line.font)
            .collect();
        assert_eq!(
            fonts,
            [
                Font::Preset("app".into()),
                Font::Family("Georgia".into()),
                Font::Family("Iosevka".into()),
            ]
        );
    }
}
