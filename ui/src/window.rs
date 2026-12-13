//! The main window: layout, shared state, settings, view options and keyboard accelerators.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use evtcore::Session;
use windows::Graphics::SizeInt32;
use windows::System::{VirtualKey, VirtualKeyModifiers};
use windows_core::{HSTRING, IInspectable, Interface};
use winui3::Microsoft::UI::Windowing::{
    AppWindow, DisplayArea, DisplayAreaFallback, OverlappedPresenter, OverlappedPresenterState, TitleBarTheme,
};
use winui3::Microsoft::UI::Xaml::Controls::{
    Button, ColumnDefinition, Control, Grid, MenuFlyout, RowDefinition, TextBlock, TextBox, ToolTipService,
};
use winui3::Microsoft::UI::Xaml::Input::{FocusManager, KeyboardAccelerator, KeyboardAcceleratorPlacementMode};
use winui3::Microsoft::UI::Xaml::Media::MicaBackdrop;
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement, GridLength, GridUnitType, UIElement, Window};

use crate::a11y;
use crate::details::Preview;
use crate::dialogs::Dialogs;
use crate::nav::Nav;
use crate::platform;
use crate::rt::{self, bbox, bstr};
use crate::settings;
use crate::strings;
use crate::table::Table;
use crate::xaml::{self, ElementTheme, Row, find, load, visibility};

thread_local! {
    static MAIN: OnceCell<Rc<Main>> = const { OnceCell::new() };
}

/// The main window. Event handlers reach it through `app()`, so they capture nothing that is
/// tied to the UI thread.
pub fn app() -> Rc<Main> {
    MAIN.with(|m| m.get().expect("main window not created").clone())
}

pub struct Main {
    pub window: Window,
    pub app_window: AppWindow,
    pub hwnd: isize,
    pub root: Grid,
    pub theme_row: Row,
    pub dialogs: Rc<Dialogs>,
    pub is_elevated: bool,
    pub poster: rt::Poster,
    pub session: RefCell<Arc<Session>>,

    pub view_title: TextBlock,
    pub view_info: TextBlock,
    pub search: TextBox,
    pub live_button: Button,
    pub live_glyph: TextBlock,

    pub tree_column: ColumnDefinition,
    pub tree_card: FrameworkElement,
    pub tree_splitter: FrameworkElement,
    pub main_area: Grid,
    pub preview_row: RowDefinition,
    pub preview_col: ColumnDefinition,
    pub preview_card: FrameworkElement,
    pub preview_splitter: FrameworkElement,
    pub content_card: FrameworkElement,
    pub content_message: TextBlock,
    pub progress: FrameworkElement,

    pub status_left: TextBlock,
    /// What the open view is doing (update_view_info).
    pub status_mid: TextBlock,
    pub status_right: TextBlock,
    pub status_bar: FrameworkElement,

    pub nav: Nav,
    pub table: Table,
    pub preview: Preview,
    pub overview: crate::overview::Overview,
    pub visual: crate::visual::Visual,
    /// The toolbar's row, fitted to the room it has.
    pub header: crate::header::Header,

    pub view: ViewState,
    pub system_dialog_open: Cell<bool>,
    pub context_menu: RefCell<Option<MenuFlyout>>,
    /// Preview pane on the right instead of below.
    pub preview_right: Cell<bool>,
    pub preview_size: Cell<(f64, f64)>,
    pub show_ms: Cell<bool>,
    pub utc: Cell<bool>,
    /// The pane that last had keyboard focus (0 tree, 1 content, 2 preview, 3 search): where
    /// F6 continues from.
    pub focus_pane: Cell<u8>,
    /// The system's text size factor that fixed sizes are scaled by.
    pub text_scale: Cell<f64>,
    /// What a small window condenses (`compact`).
    pub compact: Cell<crate::compact::Compact>,
    /// The search box is open although the window is narrow (it is in use).
    pub search_open: Cell<bool>,
    /// The preview pane was turned on while the window was too small for it: it shows anyway.
    pub preview_forced: Cell<bool>,
}

/// What shows, as Settings sets it.
pub struct ViewState {
    pub tree_pane: Cell<bool>,
    pub preview_pane: Cell<bool>,
    pub status_bar: Cell<bool>,
    /// "Default" (the system's), "Light" or "Dark".
    pub theme: RefCell<String>,
    /// The preview pane fits beside the list: while it does not, Settings greys out its
    /// "on the right" switch, which changes nothing then (compact.rs).
    pub fits_right: Cell<bool>,
    /// The Settings dialog's row while it is open, so what it shows follows the window.
    pub settings_row: RefCell<Option<Row>>,
}

const LAYOUT: &str = include_str!("markup/main_window.xaml");

/// Application-wide styles: desktop density, tool and header buttons, tabs, list rows, and
/// the colours that differ by theme (including contrast themes).
const APP_RESOURCES: &str = include_str!("markup/app_resources.xaml");

/// The height of list and tree rows at the standard text size.
pub const ROW_HEIGHT: f64 = 24.0;

/// The application's resources.
pub fn app_resources() -> &'static str {
    APP_RESOURCES
}

/// The app's icon, as drawn for the sizes Windows shows it at (packaging/make-assets.ps1).
const ICONS: [(f64, &[u8]); 6] = [
    (16.0, include_bytes!("../packaging/Assets/Square44x44Logo.targetsize-16.png")),
    (24.0, include_bytes!("../packaging/Assets/Square44x44Logo.targetsize-24.png")),
    (32.0, include_bytes!("../packaging/Assets/Square44x44Logo.targetsize-32.png")),
    (48.0, include_bytes!("../packaging/Assets/Square44x44Logo.targetsize-48.png")),
    (64.0, include_bytes!("../packaging/Assets/Square44x44Logo.targetsize-64.png")),
    (256.0, include_bytes!("../packaging/Assets/Square44x44Logo.targetsize-256.png")),
];

/// The app's icon as an image for XAML, from the drawing made for `pixels` or the next
/// size up. (The drawings are part of the executable: a build run from `target` has no
/// package to load them from.)
pub async fn icon_image(pixels: f64) -> windows_core::Result<winui3::Microsoft::UI::Xaml::Media::Imaging::WriteableBitmap> {
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use winui3::Microsoft::UI::Xaml::Media::Imaging::WriteableBitmap;
    let bytes = ICONS.iter().find(|(size, _)| *size >= pixels - 0.5).unwrap_or(&ICONS[ICONS.len() - 1]).1;
    // The PNG goes through a stream in memory, which XAML decodes. (WriteableBitmap is the
    // bitmap the projection has; it takes the picture's own size when it reads one.)
    let writer = DataWriter::new()?;
    writer.WriteBytes(bytes)?;
    let stream = InMemoryRandomAccessStream::new()?;
    stream.WriteAsync(&writer.DetachBuffer()?)?.await?;
    stream.Seek(0)?;
    let image = WriteableBitmap::CreateInstanceWithDimensions(1, 1)?;
    image.SetSourceAsync(&stream)?.await?;
    Ok(image)
}

pub fn px(v: f64) -> GridLength {
    GridLength { Value: v, GridUnitType: GridUnitType::Pixel }
}

/// Wires a drag handle: `on_drag` receives the movement in DIPs (x, y). A handle that takes
/// keyboard focus (the pane splitters) moves with the arrow keys too.
pub fn splitter(handle: &FrameworkElement, relative_to: &UIElement, on_drag: impl Fn(&Main, f64, f64) + 'static) {
    let on_drag = Rc::new(on_drag);
    {
        let on_key = rt::Local::new(on_drag.clone());
        rt::keep(handle.KeyDown(move |_, args| {
            if let Some(a) = args.as_ref() {
                // Left and Right follow what is on screen, whichever way the layout reads.
                let step = if strings::rtl() { -16.0 } else { 16.0 };
                let (dx, dy) = match a.Key().unwrap_or_default() {
                    VirtualKey::Left => (-step, 0.0),
                    VirtualKey::Right => (step, 0.0),
                    VirtualKey::Up => (0.0, -16.0),
                    VirtualKey::Down => (0.0, 16.0),
                    _ => return Ok(()),
                };
                (on_key.get())(&app(), dx, dy);
                let _ = a.SetHandled(true);
            }
            Ok(())
        }));
    }
    let on_drag = rt::Local::new(on_drag);
    let last: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
    let pos = |args: &winui3::Microsoft::UI::Xaml::Input::PointerRoutedEventArgs, rel: &UIElement| -> (f64, f64) {
        args.GetCurrentPoint(rel).and_then(|p| p.Position()).map(|p| (p.X as f64, p.Y as f64)).unwrap_or((0.0, 0.0))
    };
    {
        let (last, rel, h) = (rt::Local::new(last.clone()), rt::Local::new(relative_to.clone()), rt::Local::new(handle.clone()));
        rt::keep(handle.PointerPressed(move |_, args| {
            if let Some(a) = args.as_ref() {
                last.get().set(Some(pos(a, rel.get())));
                if let Ok(p) = a.Pointer() {
                    let _ = h.get().CapturePointer(&p);
                }
                let _ = a.SetHandled(true);
            }
            Ok(())
        }));
    }
    {
        let (last, rel) = (rt::Local::new(last.clone()), rt::Local::new(relative_to.clone()));
        rt::keep(handle.PointerMoved(move |_, args| {
            if let (Some(a), Some(prev)) = (args.as_ref(), last.get().get()) {
                let p = pos(a, rel.get());
                last.get().set(Some(p));
                (on_drag.get())(&app(), p.0 - prev.0, p.1 - prev.1);
            }
            Ok(())
        }));
    }
    for release in [true, false] {
        let (last, h) = (rt::Local::new(last.clone()), rt::Local::new(handle.clone()));
        let f = move |_: windows_core::Ref<IInspectable>,
                      args: windows_core::Ref<winui3::Microsoft::UI::Xaml::Input::PointerRoutedEventArgs>| {
            last.get().set(None);
            if let (Some(a), true) = (args.as_ref(), release)
                && let Ok(p) = a.Pointer()
            {
                let _ = h.get().ReleasePointerCapture(&p);
            }
            Ok(())
        };
        rt::keep(if release { handle.PointerReleased(f) } else { handle.PointerCaptureLost(f) });
    }
}

impl Main {
    pub fn create() -> windows_core::Result<Rc<Main>> {
        let window = Window::new()?;
        window.SetTitle(&HSTRING::from(tr!("app.name")))?;
        window.SetSystemBackdrop(&MicaBackdrop::new()?)?;
        let app_window = window.AppWindow()?;
        let hwnd = app_window.Id()?.Value as isize;

        // What the markup binds to (the projection has no setters for these controls): the theme,
        // the title bar's subtitle, and the notice over a log that could not be read.
        let theme_row = xaml::row(&[
            ("Theme", bbox(ElementTheme::DEFAULT)),
            ("Title", bstr(tr!("app.name"))),
            ("Subtitle", bstr("")),
            ("Notice", bstr("")),
            ("AccessOpen", bbox(false)),
            ("ErrorOpen", bbox(false)),
        ]);
        let root: Grid = load(LAYOUT)?;
        root.SetDataContext(&theme_row)?;
        let fe: FrameworkElement = root.cast()?;
        let dialogs = Dialogs::new(fe.clone(), theme_row.clone());

        let main = Rc::new(Main {
            view_title: find(&fe, "ViewTitle"),
            view_info: find(&fe, "ViewInfo"),
            search: find(&fe, "SearchBox"),
            live_button: find(&fe, "LiveButton"),
            live_glyph: find(&fe, "LiveGlyph"),
            tree_column: find(&fe, "TreeColumn"),
            tree_card: find(&fe, "TreeCard"),
            tree_splitter: find(&fe, "TreeSplitter"),
            main_area: find(&fe, "MainArea"),
            preview_row: find(&fe, "PreviewRow"),
            preview_col: find(&fe, "PreviewCol"),
            preview_card: find(&fe, "PreviewCard"),
            preview_splitter: find(&fe, "PreviewSplitter"),
            content_card: find(&fe, "ContentCard"),
            content_message: find(&fe, "ContentMessage"),
            progress: find(&fe, "LoadProgress"),
            status_left: find(&fe, "StatusLeft"),
            status_mid: find(&fe, "StatusMid"),
            status_right: find(&fe, "StatusRight"),
            status_bar: find(&fe, "StatusBar"),
            nav: Nav::new(&fe),
            table: Table::new(&fe),
            preview: Preview::new()?,
            overview: crate::overview::Overview::new(&fe),
            visual: crate::visual::Visual::new(&fe),
            header: crate::header::Header::new(&fe),
            view: ViewState {
                tree_pane: Cell::new(settings::get_bool(settings::key::TREE_PANE, true)),
                preview_pane: Cell::new(settings::get_bool(settings::key::PREVIEW_PANE, true)),
                status_bar: Cell::new(settings::get_bool(settings::key::STATUS_BAR, true)),
                theme: RefCell::new("Default".into()),
                fits_right: Cell::new(true),
                settings_row: RefCell::new(None),
            },
            system_dialog_open: Cell::new(false),
            context_menu: RefCell::new(None),
            // To the right by default: on today's wide screens the list keeps its height.
            preview_right: Cell::new(settings::get_bool(settings::key::PREVIEW_RIGHT, true)),
            preview_size: Cell::new((
                settings::get_f64(settings::key::PREVIEW_HEIGHT).unwrap_or(300.0).max(80.0),
                settings::get_f64(settings::key::PREVIEW_WIDTH).unwrap_or(460.0).max(160.0),
            )),
            show_ms: Cell::new(settings::get_bool(settings::key::SHOW_MILLISECONDS, false)),
            utc: Cell::new(settings::get_bool(settings::key::UTC_TIMES, false)),
            focus_pane: Cell::new(0),
            text_scale: Cell::new(a11y::text_scale()),
            compact: Cell::new(Default::default()),
            search_open: Cell::new(false),
            preview_forced: Cell::new(false),
            poster: rt::poster(),
            session: RefCell::new(Session::local()),
            window,
            app_window,
            hwnd,
            root,
            theme_row,
            dialogs,
            is_elevated: platform::is_elevated(),
        });
        MAIN.with(|m| {
            let _ = m.set(main.clone());
        });
        main.init()?;
        Ok(main)
    }

    fn init(self: &Rc<Self>) -> windows_core::Result<()> {
        let fe: FrameworkElement = self.root.cast()?;
        self.window.SetContent(&self.root)?;
        self.window.SetExtendsContentIntoTitleBar(true)?;
        let title_bar: UIElement = find(&fe, "AppTitleBar");
        self.window.SetTitleBar(&title_bar)?;
        // The title bar holds the search box, so it is the tall (48) one: the caption buttons
        // take the same height, as WinUI Gallery's do.
        if let Ok(tb) = self.app_window.TitleBar() {
            let _ = tb.SetPreferredHeightOption(winui3::Microsoft::UI::Windowing::TitleBarHeightOption::Tall);
        }
        // The app's icon, for the taskbar and Alt+Tab (the package's logos are the same drawing).
        let hicon = platform::app_icon();
        if hicon != 0 {
            let _ = self.app_window.SetIconWithIconId(winui3::Microsoft::UI::IconId { Value: hicon as u64 });
        }
        self.restore_window_placement();
        if strings::rtl() {
            // The caption buttons move to the left with the rest of the layout.
            platform::mirror_window(self.hwnd);
        }
        if strings::language() != strings::SOURCE_LANGUAGE && !strings::language().to_ascii_lowercase().starts_with("qps") {
            // Tells text shaping and screen readers which language the text is in.
            let _ = fe.SetLanguage(&HSTRING::from(strings::language()));
        }

        self.preview_card.cast::<Grid>()?.Children()?.Append(&self.preview.view.root)?;

        let rel: UIElement = self.root.cast()?;
        splitter(&self.tree_splitter, &rel, |m, dx, _| {
            let width = m.root.ActualWidth().unwrap_or(1000.0);
            let current = m.tree_column.Width().map(|w| w.Value).unwrap_or(300.0);
            let _ = m.tree_column.SetWidth(px((current + dx).clamp(140.0, (width - 320.0).max(160.0))));
        });
        set_resize_cursor(&self.tree_splitter, false);
        splitter(&self.preview_splitter, &rel, |m, dx, dy| {
            let (h, w) = m.preview_size.get();
            // The list keeps the room below which the pane would step aside (compact.rs).
            if m.preview_on_right() {
                let max = (m.main_area.ActualWidth().unwrap_or(900.0) - crate::compact::LIST_MIN_WIDTH - 4.0).max(160.0);
                m.preview_size.set((h, (w - dx).clamp(160.0, max)));
            } else {
                let max = (m.main_area.ActualHeight().unwrap_or(600.0) - crate::compact::LIST_MIN_HEIGHT - 4.0).max(80.0);
                // From the height it has on screen, which a short window may have reduced.
                let _ = h;
                m.preview_size.set(((m.preview_height() - dy).clamp(80.0, max), w));
            }
            m.apply_preview_layout();
        });

        self.wire_toolbar()?;
        self.wire_compact()?;
        self.wire_header()?;
        self.wire_tree()?;
        self.wire_table()?;
        self.wire_preview();
        self.update_search_button();
        self.add_accelerators()?;
        self.track_focus();
        self.apply_text_scale();
        {
            let poster = self.poster.clone();
            a11y::on_text_scale_changed(move || poster.post(|| app().apply_text_scale()));
        }

        if let Some(tw) = settings::get_f64(settings::key::TREE_WIDTH).filter(|&w| w >= 140.0) {
            let _ = self.tree_column.SetWidth(px(tw));
        }
        self.apply_preview_layout();
        self.apply_view_toggles();
        self.apply_theme(&settings::get(settings::key::THEME).unwrap_or_else(|| "Default".into()));

        self.window
            .Closed(|_, _| {
                let m = app();
                m.save_settings();
                m.stop_background();
                Ok(())
            })?
            .forget();

        fe.Loaded(|_, _| {
            rt::spawn(async { app().on_loaded().await });
            Ok(())
        })?
        .forget();
        self.window.Activate()?;
        Ok(())
    }

    fn wire_toolbar(self: &Rc<Self>) -> windows_core::Result<()> {
        let fe: FrameworkElement = self.root.cast()?;
        let button = |name: &str, f: fn()| -> windows_core::Result<()> {
            find::<Button>(&fe, name)
                .Click(move |_, _| {
                    f();
                    Ok(())
                })?
                .forget();
            Ok(())
        };
        button("RefreshButton", || app().refresh())?;
        button("LiveButton", || app().toggle_live())?;
        button("FilterButton", || rt::spawn(async { app().filter_current().await }))?;
        button("ClearFilterButton", || app().clear_filter())?;
        button("SearchOptions", || app().show_search_menu())?;
        button("SaveButton", || rt::spawn(async { app().save_events(false).await }))?;
        button("PropertiesButton", || rt::spawn(async { app().log_properties().await }))?;
        button("MoreButton", || app().show_more_menu())?;
        button("HelpButton", || rt::spawn(async { app().show_help().await }))?;
        button("SettingsButton", || rt::spawn(async { app().show_settings().await }))?;
        button("ContentElevate", || app().elevate())?;
        self.wire_chips(&fe)?;
        self.search
            .TextChanged(|_, _| {
                let m = app();
                m.search_changed();
                m.update_search_glyph();
                // (A box left open for its text folds once the text is gone.)
                m.apply_search_layout();
                Ok(())
            })?
            .forget();
        // Before the text box (PreviewKeyDown): it keeps Down for itself unless the caret is at
        // the end of the text.
        self.search
            .PreviewKeyDown(|_, args| {
                if let Some(a) = args.as_ref() {
                    let m = app();
                    let text = xaml::text_of(&m.search);
                    match a.Key().unwrap_or_default() {
                        // Esc clears the search; a second Esc goes back to the list.
                        VirtualKey::Escape => {
                            if text.is_empty() {
                                m.table.focus();
                            } else {
                                let _ = m.search.SetText(&HSTRING::new());
                            }
                            let _ = a.SetHandled(true);
                        }
                        // Find Next: Enter selects the first result, then each next one, and
                        // focus stays here for the next Enter. Shift+Enter goes back.
                        VirtualKey::Enter => {
                            m.search_step(!platform::shift_down());
                            let _ = a.SetHandled(true);
                        }
                        // Down goes to the list, wherever the caret is (Shift+Down still
                        // selects text).
                        VirtualKey::Down if !platform::shift_down() => {
                            m.remember_search(&text);
                            m.table.focus();
                            let _ = a.SetHandled(true);
                        }
                        _ => {}
                    }
                }
                Ok(())
            })?
            .forget();
        Ok(())
    }

    async fn on_loaded(self: Rc<Self>) {
        self.wire_pane_button();
        self.fit_caption_padding();
        // On a screen with another scale the caption buttons' room changes with it.
        if let Ok(root) = self.root.XamlRoot() {
            rt::keep(root.Changed(|_, _| {
                app().fit_caption_padding();
                Ok(())
            }));
        }
        if let Ok(icon) = icon_image(16.0 * platform::dpi_scale(self.hwnd)).await {
            let _ = find::<winui3::Microsoft::UI::Xaml::Controls::Image>(&self.root, "AppIcon").SetSource(&icon);
        }
        if self.is_elevated {
            self.set_text(&self.status_right, tr!("app.admin"));
            self.update_title();
        } else {
            self.set_text(&self.status_right, tr!("app.notelevated"));
            let _ = ToolTipService::SetToolTip(&self.status_right, &bstr(tr!("app.notelevated.tip")));
        }
        self.check_subscriptions();
        self.load_tree().await;
        self.open_startup().await;
    }

    pub fn set_text(&self, t: &TextBlock, s: &str) {
        let _ = t.SetText(&HSTRING::from(s));
    }

    /// Shows text in the status bar and has screen readers say it.
    pub fn set_status(&self, s: &str) {
        self.set_text(&self.status_left, s);
        self.announce(s, "status", false);
    }

    /// Shows text in the status bar without announcing it (timings and other detail that
    /// would only interrupt).
    pub fn set_status_quiet(&self, s: &str) {
        self.set_text(&self.status_left, s);
    }

    /// Has screen readers say `text`: the outcome of something that changed away from the
    /// keyboard focus. A newer announcement of the same `activity` replaces a waiting one.
    pub fn announce(&self, text: &str, activity: &str, important: bool) {
        a11y::announce(&self.status_left, text, activity, important);
    }

    /// The heading over the content. It is also in the window's title, so the taskbar,
    /// Alt+Tab and screen readers say which log is open.
    pub fn set_view_title(&self, title: &str) {
        self.set_text(&self.view_title, title);
        self.update_title();
    }

    /// The window's title: one text for the title bar and for everywhere else Windows shows
    /// the window (taskbar, Alt+Tab, Task Manager). It names the open log or view, the
    /// computer when it is not this one, and says when the app runs as administrator.
    pub fn update_title(&self) {
        let view = self.view_title.Text().map(|t| t.to_string_lossy()).unwrap_or_default();
        let computer = self.session().computer.clone();
        let title = match (view.is_empty(), computer) {
            (true, None) => tr!("app.name").to_string(),
            (true, Some(c)) => tr!("app.title", view = c),
            (false, None) => tr!("app.title", view = view),
            (false, Some(c)) => tr!("app.title.remote", view = view, computer = c),
        };
        let title = if self.is_elevated { tr!("app.title.admin", title = title) } else { title };
        let _ = self.window.SetTitle(&HSTRING::from(title));
        // The title bar itself names the app; beside the name, whose logs these are when
        // they are another computer's, or that the app runs as administrator.
        let subtitle = match self.session().computer.clone() {
            Some(c) => c,
            None if self.is_elevated => tr!("app.admin").to_string(),
            None => String::new(),
        };
        xaml::set(&self.theme_row, "Subtitle", &bstr(&subtitle));
    }

    /// The notice over the content when a log cannot be read: `access` when it needs
    /// administrator rights, which the notice's button restarts with. None takes it away.
    pub fn show_notice(&self, notice: Option<(&str, bool)>) {
        let (text, access) = notice.unwrap_or(("", false));
        xaml::set(&self.theme_row, "Notice", &bstr(text));
        xaml::set(&self.theme_row, "AccessOpen", &bbox(notice.is_some() && access));
        xaml::set(&self.theme_row, "ErrorOpen", &bbox(notice.is_some() && !access));
    }

    /// The search icon in the search box. It gives way to the box's clear button once there
    /// is text, and to the placeholder in a narrow window.
    pub fn update_search_glyph(&self) {
        let empty = self.search.Text().map(|t| t.is_empty()).unwrap_or(true);
        let glyph: FrameworkElement = find(&self.root, "SearchGlyph");
        let show = empty && !self.compact.get().chips;
        let _ = glyph.SetVisibility(visibility(show));
    }

    /// The title bar's pane button (part of the control's template, so found once it is
    /// loaded) shows and hides the log tree.
    fn wire_pane_button(&self) {
        let bar: FrameworkElement = find(&self.root, "AppTitleBar");
        let named = |b: &Button| b.cast::<FrameworkElement>().and_then(|f| f.Name()).is_ok_and(|n| n == "PART_PaneToggleButton");
        let Some(button) = xaml::descendant::<Button>(&bar, named) else {
            crate::log("title bar: no pane button");
            return;
        };
        rt::keep(button.Click(|_, _| {
            app().toggle_tree();
            Ok(())
        }));
        a11y::set_name(&button, tr!("toolbar.tree"));
        let _ = ToolTipService::SetToolTip(&button, &bstr(&tr!("toolbar.tree.tip", key = "Ctrl+B")));
    }

    /// The title bar's room for the caption buttons. WinUI's TitleBar makes its padding
    /// columns as wide as the buttons' insets, which are in pixels, as if they were DIPs
    /// (TitleBar::UpdatePadding), so above 100% scaling the right header and content stop
    /// well short of the buttons. It sets them only when its template is applied or the
    /// reading direction changes, so setting them here, in DIPs, lasts.
    fn fit_caption_padding(&self) {
        let bar: FrameworkElement = find(&self.root, "AppTitleBar");
        let named = |g: &Grid| g.cast::<FrameworkElement>().and_then(|f| f.Name()).is_ok_and(|n| n == "PART_LayoutRoot");
        let (Some(layout), Ok(insets)) = (xaml::descendant::<Grid>(&bar, named), self.app_window.TitleBar()) else {
            return;
        };
        let scale = self.root.XamlRoot().and_then(|r| r.RasterizationScale()).unwrap_or(1.0).max(0.5);
        let (left, right) = (insets.LeftInset().unwrap_or(0), insets.RightInset().unwrap_or(0));
        // The template's columns are by reading direction: in right-to-left, its left one
        // is beside the buttons.
        let (start, end) = if crate::strings::rtl() { (right, left) } else { (left, right) };
        for (name, inset) in [("LeftPaddingColumn", start), ("RightPaddingColumn", end)] {
            if let Some(column) = layout.FindName(&HSTRING::from(name)).ok().and_then(|c| c.cast::<ColumnDefinition>().ok()) {
                let _ = column.SetWidth(px(f64::from(inset) / scale));
            }
        }
    }

    pub fn session(&self) -> Arc<Session> {
        self.session.borrow().clone()
    }

    // -----------------------------------------------------------------------------------------
    // Layout
    // -----------------------------------------------------------------------------------------

    pub fn toggle_tree(&self) {
        self.view.tree_pane.set(!self.view.tree_pane.get());
        self.apply_view_toggles();
    }

    pub fn preview_visible(&self) -> bool {
        self.view.preview_pane.get()
    }

    /// Places the preview pane below or to the right of the event list, at its saved size.
    pub fn apply_preview_layout(&self) {
        let visible = self.preview_visible() && !self.preview_squeezed() && self.overview.panel.get() == crate::overview::Panel::Table;
        // (Below in a window too narrow for it on the right: compact.rs.)
        let right = self.preview_on_right();
        let w = self.preview_size.get().1;
        let card = self.preview_card.clone();
        let split = self.preview_splitter.clone();
        let rows = self.main_area.RowDefinitions().unwrap();
        let cols = self.main_area.ColumnDefinitions().unwrap();
        let (r1, c1) = (rows.GetAt(1).unwrap(), cols.GetAt(1).unwrap());
        if right {
            let _ = Grid::SetRow(&card, 0);
            let _ = Grid::SetColumn(&card, 2);
            let _ = Grid::SetRow(&split, 0);
            let _ = Grid::SetColumn(&split, 1);
            let _ = self.preview_row.SetHeight(px(0.0));
            let _ = r1.SetHeight(px(0.0));
            let _ = c1.SetWidth(px(if visible { 4.0 } else { 0.0 }));
            let _ = self.preview_col.SetWidth(px(if visible { w } else { 0.0 }));
        } else {
            let _ = Grid::SetRow(&card, 2);
            let _ = Grid::SetColumn(&card, 0);
            let _ = Grid::SetRow(&split, 1);
            let _ = Grid::SetColumn(&split, 0);
            let _ = self.preview_col.SetWidth(px(0.0));
            let _ = c1.SetWidth(px(0.0));
            let _ = r1.SetHeight(px(if visible { 4.0 } else { 0.0 }));
            let _ = self.preview_row.SetHeight(px(if visible { self.preview_height() } else { 0.0 }));
        }
        set_resize_cursor(&self.preview_splitter, !right);
        // Its grip lies along it.
        let grip: FrameworkElement = find(&self.root, "PreviewGrip");
        let (gw, gh) = if right { (2.0, 24.0) } else { (24.0, 2.0) };
        let _ = grip.SetWidth(gw);
        let _ = grip.SetHeight(gh);
        let v = visibility(visible);
        let _ = self.preview_card.SetVisibility(v);
        let _ = self.preview_splitter.SetVisibility(v);
    }

    pub fn apply_view_toggles(&self) {
        let _ = self.status_bar.SetVisibility(visibility(self.view.status_bar.get()));
        let tree = self.view.tree_pane.get();
        let _ = self.tree_card.SetVisibility(visibility(tree));
        let _ = self.tree_splitter.SetVisibility(visibility(tree));
        if !tree {
            let _ = self.tree_column.SetWidth(px(0.0));
        } else if self.tree_column.Width().map(|w| w.Value).unwrap_or(0.0) < 140.0 {
            let _ = self.tree_column.SetWidth(px(settings::get_f64(settings::key::TREE_WIDTH).filter(|&w| w >= 140.0).unwrap_or(300.0)));
        }
        self.apply_preview_layout();
    }

    pub fn apply_theme(&self, theme: &str) {
        let (element, title) = match theme {
            "Light" => (ElementTheme::LIGHT, TitleBarTheme::Light),
            "Dark" => (ElementTheme::DARK, TitleBarTheme::Dark),
            _ => (ElementTheme::DEFAULT, TitleBarTheme::UseDefaultAppMode),
        };
        xaml::set(&self.theme_row, "Theme", &bbox(element));
        if let Ok(tb) = self.app_window.TitleBar() {
            let _ = tb.SetPreferredTheme(title);
        }
        *self.view.theme.borrow_mut() = if matches!(theme, "Light" | "Dark") { theme } else { "Default" }.to_string();
        // The search highlight takes its colours from the theme: apply them again once the
        // new theme has reached the elements.
        rt::spawn(async {
            rt::sleep(std::time::Duration::from_millis(100)).await;
            app().highlight_preview();
        });
    }

    /// Sizes that do not follow the text by themselves: row heights.
    pub fn apply_text_scale(&self) {
        let scale = a11y::text_scale();
        self.text_scale.set(scale);
        let _ = find::<FrameworkElement>(&self.root, "TreeRowHeight").SetHeight((ROW_HEIGHT * scale).round());
        self.apply_table_row_height();
    }

    // -----------------------------------------------------------------------------------------
    // Moving between panes with the keyboard
    // -----------------------------------------------------------------------------------------

    fn track_focus(&self) {
        // A log's tabs are in the toolbar's row, but are part of the content.
        let tabs: FrameworkElement = find(&self.root, "ContentTabs");
        for (pane, element) in [(0u8, &self.tree_card), (1, &self.content_card), (1, &tabs), (2, &self.preview_card)] {
            rt::keep(element.GotFocus(move |_, _| {
                app().focus_pane.set(pane);
                Ok(())
            }));
        }
        rt::keep(self.search.GotFocus(|_, _| {
            app().focus_pane.set(3);
            Ok(())
        }));
    }

    /// F6 and Shift+F6: moves focus to the next (or previous) pane that is showing, in the
    /// order log tree, content, preview, search box.
    pub fn cycle_pane(&self, forward: bool) {
        let table = self.overview.panel.get() == crate::overview::Panel::Table;
        let tree = self.view.tree_pane.get();
        let showing = [tree, true, table && self.preview_visible() && !self.preview_squeezed(), table];
        let mut pane = self.focus_pane.get() as usize % 4;
        for _ in 0..4 {
            pane = if forward { (pane + 1) % 4 } else { (pane + 3) % 4 };
            if showing[pane] {
                break;
            }
        }
        match pane {
            0 => self.focus_tree(),
            1 if table && self.visual.is_active() => self.focus_visual(),
            1 if table => self.table.focus(),
            1 => {
                // The folder list or the overview: its first control.
                let first = FocusManager::FindFirstFocusableElement(&self.content_card).and_then(|e| e.cast::<Control>());
                if let Ok(c) = first {
                    let _ = c.Focus(FocusState::Keyboard);
                }
            }
            2 => self.preview.view.focus(),
            _ => self.focus_search(),
        }
        self.focus_pane.set(pane as u8);
    }

    // -----------------------------------------------------------------------------------------
    // Keyboard accelerators
    // -----------------------------------------------------------------------------------------

    fn add_accelerators(&self) -> windows_core::Result<()> {
        let accel = |key: VirtualKey, modifiers: VirtualKeyModifiers, action: fn(Rc<Main>)| -> windows_core::Result<()> {
            let a = KeyboardAccelerator::new()?;
            a.SetKey(key)?;
            a.SetModifiers(modifiers)?;
            a.Invoked(move |_, args| {
                if let Some(args) = args.as_ref() {
                    let _ = args.SetHandled(true);
                }
                action(app());
                Ok(())
            })?
            .forget();
            self.root.KeyboardAccelerators()?.Append(&a)?;
            Ok(())
        };
        let ctrl = VirtualKeyModifiers::Control;
        let none = VirtualKeyModifiers::None;
        let ctrl_shift = VirtualKeyModifiers(VirtualKeyModifiers::Control.0 | VirtualKeyModifiers::Shift.0);
        accel(VirtualKey::F5, none, |m| m.refresh())?;
        accel(VirtualKey::F1, none, |_| rt::spawn(async { app().show_help().await }))?;
        accel(VirtualKey::F6, none, |m| m.cycle_pane(true))?;
        accel(VirtualKey::F6, VirtualKeyModifiers::Shift, |m| m.cycle_pane(false))?;
        accel(VirtualKey::F, ctrl, |m| m.focus_search())?;
        accel(VirtualKey::F3, none, |m| m.search_step(true))?;
        accel(VirtualKey::F3, VirtualKeyModifiers::Shift, |m| m.search_step(false))?;
        accel(VirtualKey::E, ctrl, |m| m.focus_search())?;
        accel(VirtualKey::K, ctrl, |m| m.focus_search())?;
        accel(VirtualKey::L, ctrl, |m| m.focus_tree_search())?;
        accel(VirtualKey::B, ctrl, |m| m.toggle_tree())?;
        accel(VirtualKey::F, ctrl_shift, |_| rt::spawn(async { app().filter_current().await }))?;
        accel(VirtualKey::S, ctrl, |_| rt::spawn(async { app().save_events(false).await }))?;
        accel(VirtualKey::O, ctrl, |_| rt::spawn(async { app().open_saved_log().await }))?;
        self.root.SetKeyboardAcceleratorPlacementMode(KeyboardAcceleratorPlacementMode::Hidden)?;
        Ok(())
    }

    pub fn focus_search(&self) {
        self.open_search();
        let _ = self.search.Focus(FocusState::Keyboard);
        let _ = self.search.SelectAll();
    }

    pub fn focus_tree_search(&self) {
        if !self.view.tree_pane.get() {
            self.toggle_tree();
        }
        let _ = self.nav.search.Focus(FocusState::Keyboard);
        let _ = self.nav.search.SelectAll();
    }

    // -----------------------------------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------------------------------

    fn restore_window_placement(&self) {
        let scale = platform::dpi_scale(self.hwnd);
        let mut size = SizeInt32 { Width: (1320.0 * scale) as i32, Height: (840.0 * scale) as i32 };
        if let Some(s) = settings::get(settings::key::WINDOW_SIZE)
            && let Some((w, h)) = s.split_once('x')
            && let (Ok(w), Ok(h)) = (w.parse::<i32>(), h.parse::<i32>())
            && w >= 560
            && h >= 380
        {
            size = SizeInt32 { Width: w, Height: h };
        }
        // The window fits the screen it opens on: the default size is too tall for a 1080p
        // screen at 125% or 150% scaling, and a saved size may come from a larger screen.
        let area =
            DisplayArea::GetFromWindowId(self.app_window.Id().unwrap_or_default(), DisplayAreaFallback::Nearest).and_then(|d| d.WorkArea());
        if let Ok(a) = area {
            size.Width = size.Width.min(a.Width);
            size.Height = size.Height.min(a.Height);
        }
        let _ = self.app_window.Resize(size);
        if let (Ok(a), Ok(p)) = (area, self.app_window.Position()) {
            // Moved back onto the screen if the size now reaches past its edge.
            let x = p.X.clamp(a.X, (a.X + a.Width - size.Width).max(a.X));
            let y = p.Y.clamp(a.Y, (a.Y + a.Height - size.Height).max(a.Y));
            if (x, y) != (p.X, p.Y) {
                let _ = self.app_window.Move(windows::Graphics::PointInt32 { X: x, Y: y });
            }
        }
        if let Ok(p) = self.app_window.Presenter().and_then(|p| p.cast::<OverlappedPresenter>()) {
            let _ = p.SetPreferredMinimumWidth(Some((crate::compact::MIN_WIDTH * scale) as i32));
            let _ = p.SetPreferredMinimumHeight(Some((crate::compact::MIN_HEIGHT * scale) as i32));
        }
        if settings::get_bool(settings::key::MAXIMIZED, false)
            && let Ok(p) = self.app_window.Presenter().and_then(|p| p.cast::<OverlappedPresenter>())
        {
            let _ = p.Maximize();
        }
    }

    pub fn save_settings(&self) {
        let state = self.app_window.Presenter().and_then(|p| p.cast::<OverlappedPresenter>()).and_then(|p| p.State()).ok();
        if state == Some(OverlappedPresenterState::Restored)
            && let Ok(size) = self.app_window.Size()
        {
            settings::set(settings::key::WINDOW_SIZE, &format!("{}x{}", size.Width, size.Height));
        }
        settings::set_bool(settings::key::MAXIMIZED, state == Some(OverlappedPresenterState::Maximized));
        if let Ok(w) = self.tree_column.Width()
            && w.Value >= 140.0
        {
            settings::set(settings::key::TREE_WIDTH, &(w.Value as i32).to_string());
        }
        let (h, w) = self.preview_size.get();
        settings::set(settings::key::PREVIEW_HEIGHT, &(h as i32).to_string());
        settings::set(settings::key::PREVIEW_WIDTH, &(w as i32).to_string());
        settings::set_bool(settings::key::PREVIEW_RIGHT, self.preview_right.get());
        settings::set_bool(settings::key::STATUS_BAR, self.view.status_bar.get());
        settings::set_bool(settings::key::TREE_PANE, self.view.tree_pane.get());
        settings::set_bool(settings::key::PREVIEW_PANE, self.view.preview_pane.get());
        self.save_table_settings();
        self.save_nav_settings();
    }
}

/// Gives an element a resize cursor. `InputSystemCursor` is not in the projection, but its
/// factory interface is, so the cursor is made through the factory; `ProtectedCursor` is set
/// through the element's protected interface.
pub fn set_resize_cursor(e: &FrameworkElement, vertical: bool) {
    use winui3::Microsoft::UI::Input::{IInputSystemCursorStatics, InputCursor, InputSystemCursorShape};
    thread_local! {
        static CURSORS: RefCell<Option<(Option<InputCursor>, Option<InputCursor>)>> = const { RefCell::new(None) };
    }
    fn make(shape: InputSystemCursorShape) -> Option<InputCursor> {
        struct InputSystemCursor;
        impl windows_core::RuntimeName for InputSystemCursor {
            const NAME: &'static str = "Microsoft.UI.Input.InputSystemCursor";
        }
        let f: IInputSystemCursorStatics = windows_core::factory::<InputSystemCursor, IInputSystemCursorStatics>()
            .inspect_err(|e| crate::log(&format!("InputSystemCursor factory: {e:?}")))
            .ok()?;
        let mut raw = std::ptr::null_mut();
        unsafe { (Interface::vtable(&f).Create)(Interface::as_raw(&f), shape, &mut raw) }.ok().ok()?;
        let c = unsafe { IInspectable::from_raw(raw) };
        c.cast::<InputCursor>().ok()
    }
    let cursor = CURSORS.with(|c| {
        let mut c = c.borrow_mut();
        let (we, ns) = c.get_or_insert_with(|| (make(InputSystemCursorShape::SizeWestEast), make(InputSystemCursorShape::SizeNorthSouth)));
        if vertical { ns.clone() } else { we.clone() }
    });
    if let Some(c) = cursor
        && let Err(err) = e.SetProtectedCursor(&c)
    {
        crate::log(&format!("SetProtectedCursor: {err:?}"));
    }
}
