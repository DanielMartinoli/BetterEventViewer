//! The list control: its markup (built for the current columns), the rows bound to it (made
//! as they scroll into view), selection, the context menu and keys.

use super::{Col, ColState};
use crate::rt::{self, bbox, bstr, unbox_i64};
use crate::strings::{self};
use crate::window::{Main, ROW_HEIGHT, app, splitter};
use crate::xaml::{self, Row, esc, find, load, visibility};
use evtcore::{EventRecord, time};
use std::collections::HashMap;
use windows::System::VirtualKey;
use windows_core::{IInspectable, Interface};
use winui3::Microsoft::UI::Xaml::Controls::Primitives::ScrollBar;
use winui3::Microsoft::UI::Xaml::Controls::{Button, Grid, ListBox, Orientation};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, UIElement};

fn guid_text(g: Option<u128>) -> String {
    g.map(evtcore::wevt::format_guid).unwrap_or_default()
}

const GLYPH_CRITICAL: &str = crate::xaml::status::CRITICAL.0;
const GLYPH_ERROR: &str = crate::xaml::status::ERROR.0;

/// What a screen reader says for a row: the columns Event Viewer shows by default, then the
/// first line of the message once it has been read.
pub(super) fn row_name(e: &EventRecord, time: &str) -> String {
    let line = e.first_line();
    let key = if line.is_empty() { "list.row" } else { "list.row.message" };
    tr!(key, level = e.level_name, time = time, source = e.provider, id = e.event_id, task = e.task_name, message = line)
}

impl Main {
    pub fn wire_table(&self) -> windows_core::Result<()> {
        self.build_table()?;
        self.table
            .scroller
            .cast::<FrameworkElement>()?
            .LayoutUpdated(|_, _| {
                let m = app();
                m.fit_table_width();
                m.pin_vertical_bar();
                Ok(())
            })?
            .forget();
        self.table
            .scroller
            .ViewChanged(|_, _| {
                app().pin_vertical_bar();
                Ok(())
            })?
            .forget();
        self.update_live_button();
        Ok(())
    }

    fn table_xaml(cols: &[ColState], row_height: f64) -> String {
        let n = cols.len();
        let mut holders = String::new();
        let mut header_cols = String::new();
        let mut header = String::new();
        let mut row_cols = String::new();
        let mut cells = String::new();
        for (i, c) in cols.iter().enumerate() {
            let last = i == n - 1;
            holders.push_str(&format!(r#"<Border x:Name="W{i}" Width="{}" Visibility="Collapsed" />"#, c.width));
            header_cols.push_str(if last {
                r#"<ColumnDefinition Width="*" />"#
            } else {
                r#"<ColumnDefinition Width="Auto" /><ColumnDefinition Width="Auto" />"#
            });
            row_cols.push_str(if last { r#"<ColumnDefinition Width="*" />"# } else { r#"<ColumnDefinition Width="Auto" />"# });
            // Header columns alternate: a caption, then the divider that resizes it.
            let hc = i * 2;
            let align = if c.col.numeric() { "Right" } else { "Left" };
            header.push_str(&format!(
                r#"<Button x:Name="H{i}" Grid.Column="{hc}" Style="{{StaticResource HeaderButton}}" AutomationProperties.Name="{cap}"
                        AutomationProperties.HelpText="$(column.help)" HorizontalContentAlignment="{align}">
                    <Grid ColumnSpacing="6">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                        <TextBlock Text="{cap}" TextTrimming="CharacterEllipsis" />
                        <TextBlock x:Name="S{i}" Grid.Column="1" Style="{{StaticResource Glyph}}" FontSize="8" />
                    </Grid>
                </Button>"#,
                cap = esc(c.col.caption())
            ));
            if !last {
                header.push_str(&format!(
                    r#"<Grid x:Name="G{i}" Grid.Column="{}" Width="8" Background="Transparent">
                        <Border Width="1" Margin="0,6" Background="{{ThemeResource DividerStrokeColorDefaultBrush}}" HorizontalAlignment="Center" />
                    </Grid>"#,
                    hc + 1
                ));
            }
            let width = if last { String::new() } else { format!(r#" Width="{{Binding Width, ElementName=W{i}}}""#) };
            let cell = match c.col {
                Col::Level => format!(
                    r#"<Grid Grid.Column="{i}"{width} ColumnSpacing="7" Padding="0,0,10,0">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" MinWidth="16" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                        <TextBlock Text="{{Binding [LvGlyph]}}" Style="{{StaticResource RowGlyph}}" Foreground="{{ThemeResource SystemFillColorCriticalBrush}}" Visibility="{{Binding [LvRed]}}" />
                        <TextBlock Text="&#xE7BA;" Style="{{StaticResource RowGlyph}}" Foreground="{{ThemeResource SystemFillColorCautionBrush}}" Visibility="{{Binding [LvYellow]}}" />
                        <TextBlock Text="&#xE946;" Style="{{StaticResource RowGlyph}}" Foreground="{{ThemeResource InfoBrush}}" Visibility="{{Binding [LvBlue]}}" />
                        <TextBlock Text="&#xE8FD;" Style="{{StaticResource RowGlyph}}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" Visibility="{{Binding [LvGrey]}}" />
                        <TextBlock Grid.Column="1" Text="{{Binding [Level]}}" Style="{{StaticResource Cell}}" Padding="0" />
                    </Grid>"#
                ),
                Col::Message => format!(
                    r#"<TextBlock Grid.Column="{i}"{width} Text="{{Binding [Message]}}" Style="{{StaticResource Cell}}" Opacity="{{Binding [MsgOpacity]}}" />"#
                ),
                c => format!(
                    r#"<TextBlock Grid.Column="{i}"{width} Text="{{Binding [{}]}}" Style="{{StaticResource Cell}}" TextAlignment="{}" />"#,
                    c.key(),
                    if c.numeric() { "Right" } else { "Left" }
                ),
            };
            cells.push_str(&cell);
        }
        format!(
            r#"<Grid {{NS}}>
    <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="*" /></Grid.RowDefinitions>
    {holders}
    <Border x:Name="RowH" Height="{row_height}" Visibility="Collapsed" />
    <Border BorderBrush="{{ThemeResource DividerStrokeColorDefaultBrush}}" BorderThickness="0,0,0,1" Padding="4,3,4,3">
        <Grid x:Name="Header">
            <Grid.ColumnDefinitions>{header_cols}</Grid.ColumnDefinitions>
            {header}
        </Grid>
    </Border>
    <ListBox x:Name="List" Grid.Row="1" SelectionMode="Extended" Style="{{StaticResource DenseList}}" AutomationProperties.Name="$(list.name)"
             AutomationProperties.HelpText="$(list.help)"
             ScrollViewer.HorizontalScrollBarVisibility="Disabled">
        <ListBox.ItemContainerTransitions><TransitionCollection /></ListBox.ItemContainerTransitions>
        <ListBox.ItemTemplate>
            <DataTemplate>
                <Grid MinHeight="{{Binding Height, ElementName=RowH}}" Background="Transparent" AutomationProperties.Name="{{Binding [Say]}}" AutomationProperties.AccessibilityView="Raw">
                    <Grid.ColumnDefinitions>{row_cols}</Grid.ColumnDefinitions>
                    {cells}
                </Grid>
            </DataTemplate>
        </ListBox.ItemTemplate>
    </ListBox>
</Grid>"#
        )
    }

    /// Builds the header and list for the current columns. (The row template is fixed
    /// once loaded, so changing columns builds a new list.)
    pub fn build_table(&self) -> windows_core::Result<()> {
        let cols = self.table.columns.borrow().clone();
        let grid: Grid = load(&Self::table_xaml(&cols, (ROW_HEIGHT * self.text_scale.get()).round()))?;
        let fe: FrameworkElement = grid.cast()?;
        let list: ListBox = find(&fe, "List");
        *self.table.holders.borrow_mut() = (0..cols.len()).map(|i| find(&fe, &format!("W{i}"))).collect();
        *self.table.headers.borrow_mut() = (0..cols.len()).map(|i| find(&fe, &format!("H{i}"))).collect();
        *self.table.glyphs.borrow_mut() = (0..cols.len()).map(|i| find(&fe, &format!("S{i}"))).collect();
        for (i, c) in cols.iter().enumerate() {
            let col = c.col;
            let h: Button = find(&fe, &format!("H{i}"));
            rt::keep(h.Click(move |_, _| {
                app().sort_by(col);
                Ok(())
            }));
            // The context menu: right-click, or Shift+F10 / the Menu key with the header focused.
            let header = rt::Local::new(h.clone());
            rt::keep(h.ContextRequested(move |_, args| {
                if let Some(a) = args.as_ref() {
                    let m = app();
                    let target: UIElement = m.table.scroller.cast()?;
                    let menu = m.build_columns_menu();
                    let mut pos = windows::Foundation::Point::default();
                    if a.TryGetPosition(&target, &mut pos).unwrap_or(false) {
                        menu.ShowAt2(&target, pos)?;
                    } else {
                        menu.ShowAt(header.get())?;
                    }
                    *m.context_menu.borrow_mut() = Some(menu);
                    a.SetHandled(true)?;
                }
                Ok(())
            }));
            // Ctrl+Left and Ctrl+Right change the column's width (what dragging its edge does).
            rt::keep(h.KeyDown(move |_, args| {
                if let Some(a) = args.as_ref() {
                    let wider = match a.Key().unwrap_or_default() {
                        VirtualKey::Left => strings::rtl(),
                        VirtualKey::Right => !strings::rtl(),
                        _ => return Ok(()),
                    };
                    if crate::platform::ctrl_down() {
                        app().resize_column(i, if wider { 16.0 } else { -16.0 });
                        a.SetHandled(true)?;
                    }
                }
                Ok(())
            }));
            if i + 1 < cols.len() {
                let g: FrameworkElement = find(&fe, &format!("G{i}"));
                crate::window::set_resize_cursor(&g, false);
                let rel: UIElement = self.root.cast()?;
                splitter(&g, &rel, move |m, dx, _| m.resize_column(i, dx));
            }
        }
        self.wire_list(&list)?;
        *self.table.vbar.borrow_mut() = None;
        rt::keep(list.cast::<FrameworkElement>()?.Loaded(|s, _| {
            let vertical = |b: &ScrollBar| b.Orientation().is_ok_and(|o| o == Orientation::Vertical);
            if let Some(bar) = s.as_ref().and_then(|l| xaml::descendant::<ScrollBar>(l, vertical)) {
                let m = app();
                m.table.vbar_shift.set(0.0);
                *m.table.vbar.borrow_mut() = Some(bar);
                m.pin_vertical_bar();
            }
            Ok(())
        }));
        list.SetItemsSource(&self.table.vlist.source)?;
        self.table.scroller.SetContent(&grid)?;
        *self.table.grid.borrow_mut() = Some(grid);
        *self.table.list.borrow_mut() = Some(list);
        self.apply_column_widths();
        self.update_sort_glyphs();
        Ok(())
    }

    /// The table scrolls sideways as a whole (header and list together), which would take the
    /// list's vertical scroll bar, at the table's far edge, out of view. So the bar is moved
    /// back to the edge of what is in view. (Translation moves where it is hit, too.)
    fn pin_vertical_bar(&self) {
        let Some(bar) = self.table.vbar.borrow().clone() else { return };
        let Some(grid) = self.table.grid.borrow().clone() else { return };
        let s = &self.table.scroller;
        let (offset, viewport) = (s.HorizontalOffset().unwrap_or(0.0), s.ViewportWidth().unwrap_or(0.0));
        let width = grid.ActualWidth().unwrap_or(0.0);
        let shift = if viewport > 0.0 { (offset + viewport - width).min(0.0) as f32 } else { 0.0 };
        if (shift - self.table.vbar_shift.get()).abs() > 0.25 {
            self.table.vbar_shift.set(shift);
            let _ = bar.SetTranslation(windows_numerics::Vector3 { x: shift, y: 0.0, z: 0.0 });
        }
    }

    /// The height of the list's rows follows the system's text size.
    pub fn apply_table_row_height(&self) {
        if let Some(fe) = self.table.grid.borrow().as_ref().and_then(|g| g.cast::<FrameworkElement>().ok()) {
            let _ = find::<FrameworkElement>(&fe, "RowH").SetHeight((ROW_HEIGHT * self.text_scale.get()).round());
        }
    }
}

impl Main {
    /// The bound row at a view position (XAML calls this as rows scroll into view).
    pub(super) fn row_at(&self, pos: u32) -> Option<IInspectable> {
        let idx = *self.table.view.borrow().get(pos as usize)?;
        if let Some(r) = self.table.rows.borrow().get(&idx) {
            return r.cast().ok();
        }
        let row = {
            let events = self.table.events.borrow();
            let e = events.get(idx as usize)?;
            self.make_row(idx, e)
        };
        let item = row.cast().ok();
        self.table.rows.borrow_mut().insert(idx, row);
        item
    }

    pub(super) fn position_of(&self, item: &IInspectable) -> Option<u32> {
        let row: Row = item.cast().ok()?;
        let idx = unbox_i64(&xaml::get(&row, "Id")?)? as u32;
        self.table.view.borrow().iter().position(|&i| i == idx).map(|p| p as u32)
    }

    pub fn format_time(&self, ft: u64) -> String {
        if self.utc.get() { time::display_utc(ft, self.show_ms.get()) } else { time::display_local(ft, self.show_ms.get()) }
    }

    fn message_cell(&self, e: &EventRecord) -> (String, f64) {
        if !e.message.is_empty() {
            (e.first_line().to_string(), 1.0)
        } else if self.table.messages_done.get() {
            (String::new(), 1.0)
        } else {
            ("…".to_string(), 0.5)
        }
    }

    fn make_row(&self, idx: u32, e: &EventRecord) -> Row {
        let class = e.level_class();
        let vis = |b: bool| bbox(visibility(b));
        let (msg, opacity) = self.message_cell(e);
        let time = self.format_time(e.time);
        xaml::row(&[
            ("Id", bbox(idx as i64)),
            ("Say", bstr(&row_name(e, &time))),
            ("Level", bstr(&e.level_name)),
            ("LvGlyph", bstr(if class == 1 { GLYPH_CRITICAL } else { GLYPH_ERROR })),
            ("LvRed", vis(class <= 2)),
            ("LvYellow", vis(class == 3)),
            ("LvBlue", vis(class == 4)),
            ("LvGrey", vis(class == 5)),
            ("Time", bstr(&time)),
            ("Source", bstr(&e.provider)),
            ("EventId", bstr(&e.event_id.to_string())),
            ("Task", bstr(&e.task_name)),
            ("Keywords", bstr(&e.keywords_name)),
            ("User", bstr(e.user.as_deref().unwrap_or(tr!("value.na")))),
            ("Opcode", bstr(&e.opcode_name)),
            ("Log", bstr(&evtcore::channels::display_name(&e.channel))),
            ("Computer", bstr(&e.computer)),
            ("Pid", bstr(&e.pid.to_string())),
            ("Tid", bstr(&e.tid.to_string())),
            ("Record", bstr(&e.record_id.to_string())),
            ("Activity", bstr(&guid_text(e.activity))),
            ("Related", bstr(&guid_text(e.related))),
            ("Message", bstr(&msg)),
            ("MsgOpacity", bbox(opacity)),
        ])
    }

    /// Re-creates visible rows (after a time display change).
    pub fn refresh_rows(&self) {
        self.table.rows.borrow_mut().clear();
        let selected = self.table.selected_event.get();
        self.reset_list();
        if let Some(s) = selected {
            self.select_event(s, false);
        }
        self.refresh_visual_rows();
    }

    fn wire_list(&self, list: &ListBox) -> windows_core::Result<()> {
        list.SelectionChanged(|_, _| {
            let m = app();
            if m.table.suppress_selection.get() {
                return Ok(());
            }
            let sel = m.primary_selection();
            m.table.selected_event.set(sel);
            m.show_preview(sel);
            m.update_event_commands();
            Ok(())
        })?
        .forget();
        list.DoubleTapped(|_, args| {
            let Some(a) = args.as_ref() else { return Ok(()) };
            let m = app();
            if xaml::row_id(&a.OriginalSource()?, "Id").is_some() {
                rt::spawn(async { app().event_properties().await });
            }
            let _ = m;
            Ok(())
        })?
        .forget();
        // The context menu: right-click a row, or Shift+F10 / the Menu key for the selection.
        list.ContextRequested(|_, args| {
            let Some(a) = args.as_ref() else { return Ok(()) };
            let m = app();
            let Some(list) = m.table.list() else { return Ok(()) };
            let target: UIElement = list.cast()?;
            let mut pos = windows::Foundation::Point::default();
            let pointer = a.TryGetPosition(&target, &mut pos).unwrap_or(false);
            if pointer
                && let Some(idx) = a.OriginalSource().ok().and_then(|s| xaml::row_id(&s, "Id")).map(|i| i as u32)
                && !m.selected_events().contains(&idx)
            {
                m.select_event(idx, false);
            }
            let menu = m.build_event_menu();
            let row = list
                .SelectedIndex()
                .ok()
                .filter(|i| *i >= 0)
                .and_then(|i| list.ContainerFromIndex(i).ok())
                .and_then(|c| c.cast::<FrameworkElement>().ok());
            match row {
                Some(row) if !pointer => menu.ShowAt(&row)?,
                _ => menu.ShowAt2(&target, pos)?,
            }
            *m.context_menu.borrow_mut() = Some(menu);
            a.SetHandled(true)?;
            Ok(())
        })?
        .forget();
        list.PreviewKeyDown(|_, args| {
            if let Some(a) = args.as_ref() {
                app().table_key(a);
            }
            Ok(())
        })?
        .forget();
        Ok(())
    }

    fn table_key(&self, e: &winui3::Microsoft::UI::Xaml::Input::KeyRoutedEventArgs) {
        let ctrl = crate::platform::ctrl_down();
        let handled = match e.Key().unwrap_or_default() {
            VirtualKey::Enter => {
                rt::spawn(async { app().event_properties().await });
                true
            }
            VirtualKey::C if ctrl => {
                self.copy_events(crate::commands::CopyFormat::Details);
                true
            }
            _ => false,
        };
        if handled {
            let _ = e.SetHandled(true);
        }
    }

    /// The event the preview follows: the anchor of the selection.
    fn primary_selection(&self) -> Option<u32> {
        let list = self.table.list()?;
        let pos = list.SelectedIndex().ok()?;
        if pos < 0 {
            return None;
        }
        self.table.view.borrow().get(pos as usize).copied()
    }

    /// Selected events (event indices), in view order.
    pub fn selected_events(&self) -> Vec<u32> {
        let Some(list) = self.table.list() else { return Vec::new() };
        let Ok(sel) = list.SelectedItems() else { return Vec::new() };
        let mut out: Vec<u32> = (0..sel.Size().unwrap_or(0))
            .filter_map(|i| sel.GetAt(i).ok())
            .filter_map(|item| {
                let row: Row = item.cast().ok()?;
                Some(unbox_i64(&xaml::get(&row, "Id")?)? as u32)
            })
            .collect();
        let view = self.table.view.borrow();
        let pos: HashMap<u32, usize> = if out.len() > 1 { view.iter().enumerate().map(|(p, &i)| (i, p)).collect() } else { HashMap::new() };
        out.sort_by_key(|i| pos.get(i).copied().unwrap_or(0));
        out
    }

    pub fn select_event(&self, idx: u32, focus: bool) {
        let Some(list) = self.table.list() else { return };
        let pos = self.table.view.borrow().iter().position(|&i| i == idx);
        let Some(pos) = pos else { return };
        let _ = list.SetSelectedIndex(pos as i32);
        if let Some(item) = self.row_at(pos as u32) {
            let _ = list.ScrollIntoView(&item);
        }
        if focus {
            self.table.focus();
        }
    }

    /// Moves the selection by `delta` rows (Event Properties' previous / next).
    pub fn step_selection(&self, delta: i32) -> Option<u32> {
        let list = self.table.list()?;
        let pos = list.SelectedIndex().ok()?;
        let next = pos + delta;
        if pos < 0 || next < 0 || next as usize >= self.table.view.borrow().len() {
            return None;
        }
        let idx = self.table.view.borrow()[next as usize];
        self.select_event(idx, false);
        Some(idx)
    }
}

impl Main {
    /// Shows a message that arrived for one event in its row, if the row exists.
    pub fn update_row_message(&self, idx: u32, e: &EventRecord) {
        if let Some(r) = self.table.rows.borrow().get(&idx) {
            xaml::set(r, "Message", &bstr(e.first_line()));
            xaml::set(r, "MsgOpacity", &bbox(1.0f64));
            xaml::set(r, "Say", &bstr(&row_name(e, &self.format_time(e.time))));
        }
    }
}
