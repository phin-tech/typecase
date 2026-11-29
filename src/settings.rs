//! A settings window's frame: a sidebar of sections, with a search box, and the chosen section
//! beside it. The app gives each [`Section`] a name, maybe an icon, and what to draw; Typecase
//! brings [`Section::appearance`], which is the theme picker.
//!
//! It's gpui-kit's `Settings`, one page to a section. An app that wants gpui-kit's own fields,
//! grouped and resettable, gives a page of them with [`Section::page`].
//!
//! What a section changes, and saving it, are the app's: a section is drawn from the app's state
//! each frame, as any view is.
//!
//! The controls, so every app's settings look alike: a switch for something on or off, a
//! [`Choice`] for one of several things, and a [`crate::font_picker::FontPicker`] for a font.

use std::rc::Rc;

use gpui_kit::component::button::Button;
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::setting::{SelectIndex, SettingGroup, SettingItem, SettingPage, Settings};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _};
use gpui_kit::*;

#[cfg(target_os = "macos")]
use crate::full_screen;
use crate::theme::{self, Appearance, ThemePicker};

type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A section of the settings: a line in the sidebar, and what's shown when it's chosen.
#[derive(Clone)]
pub struct Section {
    name: SharedString,
    icon: Option<Icon>,
    description: Option<SharedString>,
    keywords: Vec<SharedString>,
    body: Body,
}

#[derive(Clone)]
enum Body {
    Draw(Draw),
    Page(Box<SettingPage>),
}

impl Section {
    /// A section that draws itself with `draw`, as a view would, each time it's shown.
    pub fn new<E: IntoElement>(
        name: impl Into<SharedString>,
        draw: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            icon: None,
            description: None,
            keywords: Vec::new(),
            body: Body::Draw(Rc::new(move |window, cx| {
                draw(window, cx).into_any_element()
            })),
        }
    }

    /// A page of gpui-kit setting groups, as it is, titled `name`.
    pub fn page(name: impl Into<SharedString>, page: SettingPage) -> Self {
        let name = name.into();
        Self {
            body: Body::Page(Box::new(page.title(name.clone()))),
            name,
            icon: None,
            description: None,
            keywords: Vec::new(),
        }
    }

    /// Light, dark or the system's, and a theme for each: [`ThemePicker`].
    pub fn appearance() -> Self {
        Self::new("Appearance", |_, _| {
            div()
                .p_4()
                .child(ThemePicker::new("typecase-settings-appearance"))
        })
        .icon(Appearance::Light.icon())
        .keywords(["theme", "dark", "light", "colour", "color"])
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// A line under the section's name, at the top of its pane.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Words the search box finds the section by, besides its name.
    pub fn keywords<S: Into<SharedString>>(mut self, words: impl IntoIterator<Item = S>) -> Self {
        self.keywords.extend(words.into_iter().map(Into::into));
        self
    }

    pub fn name(&self) -> &SharedString {
        &self.name
    }

    fn into_page(self) -> SettingPage {
        let mut page =
            match self.body {
                Body::Page(page) => *page,
                Body::Draw(draw) => {
                    let keywords: Vec<SharedString> = std::iter::once(self.name.clone())
                        .chain(self.keywords)
                        .collect();
                    SettingPage::new(self.name).resettable(false).group(
                        SettingGroup::new().item(
                            SettingItem::render(move |_, window, cx| draw(window, cx))
                                .keywords(keywords),
                        ),
                    )
                }
            };
        if let Some(icon) = self.icon {
            page = page.icon(icon);
        }
        if let Some(description) = self.description {
            page = page.description(description);
        }
        page
    }
}

type Choose = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// One of several things, as a pop-up button: the one chosen on it, and a menu of them all with
/// that one ticked. It's the control for a setting that's one of a few, as a switch is for one
/// that's on or off.
#[derive(IntoElement)]
pub struct Choice {
    id: ElementId,
    options: Vec<SharedString>,
    chosen: Option<usize>,
    disabled: bool,
    on_choose: Option<Choose>,
}

impl Choice {
    /// `options` in the menu's order, and the one at `chosen` on the button.
    pub fn new<S: Into<SharedString>>(
        id: impl Into<ElementId>,
        options: impl IntoIterator<Item = S>,
        chosen: Option<usize>,
    ) -> Self {
        Self {
            id: id.into(),
            options: options.into_iter().map(Into::into).collect(),
            chosen,
            disabled: false,
            on_choose: None,
        }
    }

    /// Called with the option chosen from the menu, by its place in `options`.
    pub fn on_choose(mut self, choose: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_choose = Some(Rc::new(choose));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Choice {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let label = self
            .chosen
            .and_then(|at| self.options.get(at).cloned())
            .unwrap_or_else(|| "—".into());
        let (options, chosen, on_choose) = (self.options, self.chosen, self.on_choose);
        Button::new(self.id)
            .outline()
            .small()
            .label(label)
            .dropdown_caret(true)
            .disabled(self.disabled)
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                for (at, option) in options.iter().enumerate() {
                    let on_choose = on_choose.clone();
                    menu = menu.item(
                        PopupMenuItem::new(option.clone())
                            .checked(chosen == Some(at))
                            .on_click(move |_, window, cx| {
                                if let Some(choose) = &on_choose {
                                    choose(at, window, cx);
                                }
                            }),
                    );
                }
                menu
            })
    }
}

/// The sidebar and the pane, filling whatever it's put in. [`open_window`] gives it a window
/// of its own.
pub struct SettingsFrame {
    sections: Vec<Section>,
    shown: usize,
    /// Bumped to show a section from code: gpui-kit keeps its choice in state keyed by id, so a
    /// new id starts it again on the section asked for.
    generation: usize,
    _appearance: Subscription,
}

impl SettingsFrame {
    /// Starts on the first section. It follows the system's appearance while it lives, so it can
    /// be a window's root view.
    pub fn new(sections: Vec<Section>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            sections,
            shown: 0,
            generation: 0,
            _appearance: theme::follow_system(window, cx),
        }
    }

    /// The sections' names, in order.
    pub fn names(&self) -> impl Iterator<Item = &SharedString> {
        self.sections.iter().map(|section| &section.name)
    }

    /// Shows the section called `name`, returning whether there is one.
    pub fn show(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let Some(at) = self
            .sections
            .iter()
            .position(|section| section.name == name)
        else {
            return false;
        };
        self.shown = at;
        self.generation += 1;
        cx.notify();
        true
    }

    /// Replaces the sections, as when a plugin adds one, starting again on the first.
    pub fn set_sections(&mut self, sections: Vec<Section>, cx: &mut Context<Self>) {
        self.sections = sections;
        self.shown = 0;
        self.generation += 1;
        cx.notify();
    }
}

impl Render for SettingsFrame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = self.sections.iter().cloned().map(Section::into_page);
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                Settings::new(ElementId::NamedInteger(
                    "typecase-settings".into(),
                    self.generation as u64,
                ))
                .pages(pages)
                .with_group_variant(GroupBoxVariant::Normal)
                .sidebar_width(rems(15.5).to_pixels(window.rem_size()))
                .default_selected_index(SelectIndex {
                    page_ix: self.shown,
                    group_ix: None,
                }),
            )
    }
}

/// The settings window that's open, so asking again brings it forward.
struct Open(AnyWindowHandle, WeakEntity<SettingsFrame>);

impl Global for Open {}

/// Opens a window for settings, as [`gpui_kit::open_window`] does, that can't go full screen. It's how
/// [`open_window`] opens its own, for an app that has a view around its [`SettingsFrame`].
///
/// macOS gives such a window no full-screen button, though it can still be resized, and a tiling window manager floats
/// it rather than tiling it as a main window. The window is shown as `options` ask, once that's set.
pub fn open<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> Result<(AnyWindowHandle, Entity<V>)> {
    #[cfg(target_os = "macos")]
    {
        let (show, focus) = (options.show, options.focus);
        let hidden = WindowOptions {
            show: false,
            focus: false,
            ..options
        };
        let (handle, view) = gpui_kit::open_window(hidden, cx, |window, cx| {
            full_screen::disallow(window);
            build(window, cx)
        })?;
        if show {
            handle.update(cx, |_, window, _| {
                if focus {
                    window.activate_window();
                } else {
                    full_screen::show_behind_focus(window);
                }
            })?;
        }
        Ok((handle, view))
    }
    #[cfg(not(target_os = "macos"))]
    gpui_kit::open_window(options, cx, build)
}

/// Opens the settings in a window of their own, titled `title`, or brings forward the one
/// that's open. It's the app's `Settings…` (`cmd-,`).
pub fn open_window(
    title: impl Into<SharedString>,
    sections: Vec<Section>,
    cx: &mut App,
) -> Result<Entity<SettingsFrame>> {
    if let Some(Open(handle, frame)) = cx.try_global::<Open>()
        && let Some(frame) = frame.upgrade()
    {
        let handle = *handle;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return Ok(frame);
        }
    }
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(760.), px(540.)),
            cx,
        ))),
        ..Default::default()
    };
    let (handle, frame) = open(options, cx, |window, cx| {
        cx.new(|cx| SettingsFrame::new(sections, window, cx))
    })?;
    cx.set_global(Open(handle, frame.downgrade()));
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, InteractiveElement as _, Modifiers, ParentElement as _,
        TestAppContext, VisualTestContext, WindowOptions, div, px, size,
    };

    use super::{Section, SettingsFrame, open};
    use crate::theme;

    fn general() -> Section {
        Section::new("General", |_, _| {
            div()
                .debug_selector(|| "general-pane".into())
                .child("Open the inbox on launch")
        })
        .keywords(["inbox"])
    }

    fn accounts() -> Section {
        Section::new("Accounts", |_, _| {
            div()
                .debug_selector(|| "accounts-pane".into())
                .child("Signed in as sam")
        })
        .description("Where your notes sync to")
    }

    fn frame(cx: &mut TestAppContext) -> (Entity<SettingsFrame>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
        });
        let sections = vec![general(), accounts(), Section::appearance()];
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx: &mut Context<Root>| {
            let frame = cx.new(|cx| SettingsFrame::new(sections, window, cx));
            made = Some(frame.clone());
            Root::new(frame, window, cx)
        });
        cx.simulate_resize(size(px(900.), px(600.)));
        draw(cx);
        (made.unwrap(), cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Clicks the line in the sidebar for the section at `at`. gpui-kit gives each line the id
    /// `0-{at}`, and no accessible name the tests can see.
    fn choose(at: usize, cx: &mut VisualTestContext) {
        let line = cx.update(|window, _| window.find(format!("0-{at}")).bounds());
        cx.simulate_click(line.center(), Modifiers::none());
        draw(cx);
    }

    /// Opens a settings window as `options` ask, and says whether it was given the keyboard.
    fn is_active_once_opened(options: WindowOptions, cx: &mut TestAppContext) -> bool {
        let (handle, _) = cx
            .update(|cx| {
                gpui_kit::init(cx);
                theme::init(cx);
                open(options, cx, |window, cx| {
                    cx.new(|cx| SettingsFrame::new(vec![general()], window, cx))
                })
            })
            .unwrap();
        cx.run_until_parked();
        handle
            .update(cx, |_, window, _| window.is_window_active())
            .unwrap()
    }

    #[gpui_kit::test]
    fn the_window_is_given_the_keyboard_as_it_opens(cx: &mut TestAppContext) {
        assert!(is_active_once_opened(WindowOptions::default(), cx));
    }

    #[gpui_kit::test]
    fn a_window_asked_for_hidden_stays_out_of_the_way(cx: &mut TestAppContext) {
        let options = WindowOptions {
            show: false,
            focus: false,
            ..WindowOptions::default()
        };
        assert!(!is_active_once_opened(options, cx));
    }

    #[gpui_kit::test]
    fn it_starts_on_the_first_section(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        assert!(cx.debug_bounds("general-pane").is_some());
        assert!(cx.debug_bounds("accounts-pane").is_none());
        let names: Vec<String> = frame.read_with(cx, |frame, _| {
            frame.names().map(|n| n.to_string()).collect()
        });
        assert_eq!(names, ["General", "Accounts", "Appearance"]);
    }

    #[gpui_kit::test]
    fn clicking_a_section_shows_it(cx: &mut TestAppContext) {
        let (_, cx) = frame(cx);
        choose(1, cx);
        assert!(cx.debug_bounds("accounts-pane").is_some());
        assert!(cx.debug_bounds("general-pane").is_none());
    }

    #[gpui_kit::test]
    fn a_section_can_be_shown_from_code(cx: &mut TestAppContext) {
        let (frame, cx) = frame(cx);
        let shown = cx.update(|_, cx| frame.update(cx, |frame, cx| frame.show("Accounts", cx)));
        assert!(shown);
        draw(cx);
        assert!(cx.debug_bounds("accounts-pane").is_some());
        let missing = cx.update(|_, cx| frame.update(cx, |frame, cx| frame.show("Nope", cx)));
        assert!(!missing);
    }

    #[gpui_kit::test]
    fn the_appearance_section_changes_the_theme(cx: &mut TestAppContext) {
        let (_, cx) = frame(cx);
        let heard = Rc::new(Cell::new(false));
        let seen = heard.clone();
        cx.update(|_, cx| theme::on_change(cx, move |_, _| seen.set(true)));
        choose(2, cx);
        let swatch = cx
            .debug_bounds("theme-swatch-Gruvppuccin Dark")
            .expect("the picker's swatches");
        cx.simulate_click(swatch.center(), Modifiers::none());
        draw(cx);
        assert_eq!(
            cx.update(|_, cx| theme::settings(cx).dark.to_string()),
            "Gruvppuccin Dark"
        );
        assert!(heard.get(), "the app hears of it, to save it");
    }

    #[gpui_kit::test]
    fn asking_for_the_window_again_brings_back_the_one_open(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx);
        });
        let first = cx.update(|cx| super::open_window("Settings", vec![general()], cx).unwrap());
        let again = cx.update(|cx| super::open_window("Settings", vec![general()], cx).unwrap());
        assert_eq!(first.entity_id(), again.entity_id());
        assert_eq!(cx.windows().len(), 1);
    }
}
